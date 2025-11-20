




<div align=center> <img src="https://sansme.oss-cn-beijing.aliyuncs.com/%E5%9B%BE%E7%89%879_compressed.png" width="1080" height="480"></div>


# 🛠️ Image Cropper

> 一个专为游戏 Mod 开发者设计的素材处理工具。
> 结合了 **Web控制 +Rust 缩放** +**NVIDIA 压缩**。

## ✨ 核心特性

* **所见即所得的构图**：
* **画质流水线**：
  * **前端**：将裁剪区域以 **1:1 原始像素** 无损传输给后端。
  * **Rust**：使用 **Lanczos3** 算法进行工业级下采样 ，保留锐利的纹理细节。
  * **NVIDIA**：调用 `nvcompress` 进行硬件加速的 BC7/BC3 压缩，生成dds。
* 使用方式：
  * 单文件 EXE 分发（内嵌 Web 资源）。
  * 支持手动指定 `nvcompress.exe` 路径，配置自动持久化。
  * 处理完成后自动触发浏览器下载。

## 🚀 快速开始

### 1. 环境准备

本工具依赖 NVIDIA Texture Tools 进行最终的 DDS 压缩。

1. 下载并安装 [NVIDIA Texture Tools Exporter (Standalone)](https://developer.nvidia.com/nvidia-texture-tools-exporter).
2. 找到安装目录下的 **`nvcompress.exe`** (注意：**不是** `nvtt_export.exe`)。
   * *通常位于：`C:\Program Files\NVIDIA Corporation\NVIDIA Texture Tools\nvcompress.exe`*

### 2. 运行软件

1. 双击运行 `mod_cropper.exe`。
2. 程序会自动打开默认浏览器访问操作界面。
3. **设置路径**：
   * 如果是第一次运行，且 `nvcompress.exe` 不在同级目录。
   * 点击界面左上角的 **“⚙️ 指定 nvcompress.exe 路径”** 按钮，选择你电脑上的 `nvcompress.exe`。
4. **开始制作**：
   * 拖入图片 -> 调整框选范围 -> 点击 **“生成 DDS”**。

## 🏗️ 构建指南 (Build from Source)

如果你想自己修改源码或编译，请按以下步骤操作。

### 前置要求

* [Rust](https://www.rust-lang.org/) (Cargo) 环境。

### 编译步骤

1. 克隆项目：

   ```bash
   git clone https://github.com/your-repo/image_cropper.git
   cd image_cropper
   ```
2. 安装依赖并编译：

   ```bash
   # 添加必要依赖 (如果 Cargo.toml 未更新)
   cargo add axum tokio tower-http serde serde_json rust-embed webbrowser uuid mime_guess image rfd once_cell chrono

   # 编译发布版
   cargo build --release
   ```
3. 获取产物：
   编译完成后，可执行文件位于 `target/release/mod_cropper.exe`。

## 📂 目录结构

```text
mod_cropper/
├── assets/
│   └── index.html      # 前端 UI 代码 (内嵌到 exe 中)
├── src/
│   └── main.rs         # Rust 后端逻辑
├── Cargo.toml          # 项目依赖配置
├── README.md           # 说明文档
└── mod_cropper.exe     # 最终编译产物
```

## 📝 常见问题

**Q: 生成 DDS 时提示“失败”？**
A: 请检查是否正确设置了 `nvcompress.exe` 的路径。你可以点击“设置环境”按钮重新选择。

**Q: 为什么生成的图片比预览的更清晰？**
A: 因为预览使用的是浏览器快速渲染，而最终生成使用的是服务器端的高质量 Lanczos3 算法。

**Q: 支持哪些 DDS 格式？**

* **BC7**: 现代游戏引擎 (UE4/5, Unity HDRP) 推荐格式，画质最好。
* **BC3 (DXT5)**: 经典格式，支持透明通道，兼容性极好。
* **BC1 (DXT1)**: 适用于无透明通道的图片，体积最小。

## 📄 License

MIT License
