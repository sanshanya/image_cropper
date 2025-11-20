use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Multipart},
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use image::imageops::FilterType;
use once_cell::sync::Lazy;
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::{fs::File, path::PathBuf, process::Command, sync::RwLock, time::Instant};
use tokio::fs;
use uuid::Uuid; // 用于刷新stdout

// --- 嵌入资源 ---
#[derive(RustEmbed)]
#[folder = "assets/"]
struct Assets;

// --- 配置结构 ---
#[derive(Serialize, Deserialize, Clone)]
struct AppConfig {
    nvtt_path: Option<PathBuf>,
}

// --- 全局变量 ---
static APP_CONFIG: Lazy<RwLock<AppConfig>> = Lazy::new(|| {
    let config = load_config().unwrap_or_else(|| AppConfig { nvtt_path: None });
    RwLock::new(config)
});
const CONFIG_FILE_NAME: &str = "mod_cropper_config.json";

fn load_config() -> Option<AppConfig> {
    let file = File::open(CONFIG_FILE_NAME).ok()?;
    serde_json::from_reader(file).ok()
}
fn save_config(config: &AppConfig) {
    if let Ok(file) = File::create(CONFIG_FILE_NAME) {
        let _ = serde_json::to_writer_pretty(file, config);
    }
}

// --- 日志辅助函数 ---
fn log(msg: &str) {
    // 添加时间戳或其他装饰
    let time = chrono::Local::now().format("%H:%M:%S");
    println!("[{}] {}", time, msg);
    // 强制刷新 stdout 确保用户立即看到
    let _ = std::io::stdout().flush();
}

#[tokio::main]
async fn main() {
    let output_dir = PathBuf::from("output");
    if !output_dir.exists() {
        let _ = fs::create_dir(&output_dir).await;
    }

    let app = Router::new()
        .route("/", get(index_handler))
        .route("/index.html", get(index_handler))
        .route("/process", post(process_image)) // 这个接口现在返回文件流
        .route("/set-nvtt", post(set_nvtt_path))
        .layer(DefaultBodyLimit::max(200 * 1024 * 1024));

    let port = 3000;
    let addr = format!("127.0.0.1:{}", port);

    println!("========================================");
    println!("Mod Cropper Ultimate (v1.1) 已启动");
    println!("服务地址: http://{}", addr);
    println!("日志控制台已就绪...");
    println!("========================================");

    let _ = webbrowser::open(&format!("http://{}", addr));
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn index_handler(uri: Uri) -> impl IntoResponse {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match Assets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            ([(header::CONTENT_TYPE, mime.as_ref())], content.data).into_response()
        }
        None => (StatusCode::NOT_FOUND, "404 Not Found").into_response(),
    }
}

#[derive(Serialize)]
struct SimpleResponse {
    success: bool,
    error: Option<String>,
    path: String,
}

async fn set_nvtt_path() -> Json<SimpleResponse> {
    log("请求: 打开文件选择框...");
    let result = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .add_filter("exe", &["exe"])
            .set_title("选择 nvcompress.exe")
            .pick_file()
    })
    .await
    .unwrap_or(None);

    if let Some(path) = result {
        let filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if !filename.contains("nvcompress") {
            log("错误: 用户选择了非 nvcompress 文件");
            return Json(SimpleResponse {
                success: false,
                path: "".into(),
                error: Some("请选择 nvcompress.exe".into()),
            });
        }
        {
            let mut config = APP_CONFIG.write().unwrap();
            config.nvtt_path = Some(path.clone());
            save_config(&config);
        }
        log(&format!("设置路径成功: {:?}", path));
        Json(SimpleResponse {
            success: true,
            path: path.to_string_lossy().to_string(),
            error: None,
        })
    } else {
        log("用户取消了文件选择");
        Json(SimpleResponse {
            success: false,
            path: "".into(),
            error: Some("取消选择".into()),
        })
    }
}

// --- 核心修改：直接返回 Response (文件流) ---
async fn process_image(mut multipart: Multipart) -> Response {
    let start_time = Instant::now();
    log(">>> 收到新任务: 开始处理...");

    let mut source_bytes = Vec::new();
    let mut format_arg = "bc7".to_string();
    let mut target_w = 512u32;
    let mut target_h = 512u32;

    // 1. 接收数据
    loop {
        let next_field = multipart.next_field().await;
        match next_field {
            Ok(Some(field)) => {
                let name = field.name().unwrap_or("").to_string();
                if name == "file" {
                    if let Ok(data) = field.bytes().await {
                        source_bytes = data.to_vec();
                    }
                } else if name == "format" {
                    if let Ok(txt) = field.text().await {
                        format_arg = txt;
                    }
                } else if name == "target_w" {
                    if let Ok(txt) = field.text().await {
                        target_w = txt.parse().unwrap_or(512);
                    }
                } else if name == "target_h" {
                    if let Ok(txt) = field.text().await {
                        target_h = txt.parse().unwrap_or(512);
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                log(&format!("上传中断: {}", e));
                return (StatusCode::BAD_REQUEST, format!("Upload Error: {}", e)).into_response();
            }
        }
    }

    if source_bytes.is_empty() {
        log("错误: 未接收到图片数据");
        return (StatusCode::BAD_REQUEST, "No image data received").into_response();
    }

    log(&format!(
        "参数: {}x{} | 格式: {}",
        target_w, target_h, format_arg
    ));

    // 2. 获取路径
    let cmd_path = {
        let config = APP_CONFIG.read().unwrap();
        if let Some(ref p) = config.nvtt_path {
            p.clone()
        } else if PathBuf::from("nvcompress.exe").exists() {
            PathBuf::from(".\\nvcompress.exe")
        } else {
            PathBuf::from("nvcompress")
        }
    };

    let temp_png_path = PathBuf::from("output").join(format!("temp_{}.png", Uuid::new_v4()));

    // 3. Rust 缩放
    log("步骤1: Rust Lanczos3 缩放中...");
    let resize_task = tokio::task::spawn_blocking(move || {
        let img = image::load_from_memory(&source_bytes).map_err(|e| e.to_string())?;
        let resized = img.resize_exact(target_w, target_h, FilterType::Lanczos3);
        resized.save(&temp_png_path).map_err(|e| e.to_string())?;
        Ok::<PathBuf, String>(temp_png_path)
    })
    .await;

    let ready_png_path = match resize_task {
        Ok(Ok(p)) => p,
        Ok(Err(e)) => {
            log(&format!("图片解码/缩放失败: {}", e));
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Image Error: {}", e),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Task Panic: {}", e),
            )
                .into_response()
        }
    };

    // 4. NVTT 压缩
    log("步骤2: 调用 nvcompress 压缩中...");
    let output_filename = format!("mod_asset_{}.dds", Uuid::new_v4());
    let output_path = PathBuf::from("output").join(&output_filename);

    let output = Command::new(&cmd_path)
        .arg(format!("-{}", format_arg))
        .arg("-production")
        .arg("-alpha")
        .arg("-silent")
        .arg(&ready_png_path)
        .arg(&output_path)
        .output();

    // 清理临时 PNG
    let _ = fs::remove_file(&ready_png_path).await;

    match output {
        Ok(res) => {
            if res.status.success() {
                log(&format!("压缩完成! 耗时: {:.2?}s", start_time.elapsed()));

                // 5. 读取生成的 DDS 并返回
                match fs::read(&output_path).await {
                    Ok(file_bytes) => {
                        // 读取后删除服务器上的 DDS (因为已经传给用户了)
                        let _ = fs::remove_file(&output_path).await;
                        log(">>> 文件已发送给客户端, 清理临时文件.");

                        // 构建下载响应
                        Response::builder()
                            .status(StatusCode::OK)
                            .header(header::CONTENT_TYPE, "application/octet-stream")
                            .header(
                                header::CONTENT_DISPOSITION,
                                format!("attachment; filename=\"{}\"", output_filename),
                            )
                            .body(Body::from(file_bytes))
                            .unwrap()
                    }
                    Err(e) => {
                        log(&format!("读取生成文件失败: {}", e));
                        (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            "Failed to read generated file",
                        )
                            .into_response()
                    }
                }
            } else {
                let err = String::from_utf8_lossy(&res.stderr).to_string();
                log(&format!("NVTT 报错: {}", err));
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("NVTT Error: {}", err),
                )
                    .into_response()
            }
        }
        Err(e) => {
            log(&format!("无法启动 nvcompress: {}", e));
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to start nvcompress: {}", e),
            )
                .into_response()
        }
    }
}
