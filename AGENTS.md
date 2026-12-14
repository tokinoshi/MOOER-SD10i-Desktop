# MOOER SD10i

在电脑上通过蓝牙控制 MOOER SD10i 箱头的 Windows 程序，纯 Rust：界面用 Dioxus 0.7（desktop，WebView2），不用 Node.js。界面中文，和用户用中文交流；代码、标识符、提交信息用英文。

## 目录

- `src/protocol/`：
  - `frame.rs`：帧 `AA 55 | 长度 u16 小端 | 负载 | CRC-16/GSM（高字节在前）`，拼回分成几次通知的回包；拒绝发 `B2`（恢复出厂）、`B3`（改蓝牙名）、`C4`（固件升级）。
  - `catalog.rs`：七个模块、型号编号、旋钮范围和存放位置（`slot`）、存法（`index`）。
  - `codec.rs`：预设和各命令的负载。音色按箱头的原值保存（`values` 是十个 u16），认不出的型号和值原样带回箱头。测试用 `fixtures/amp.json`（箱头上读出的真实回包）。
- `src/amp.rs`：btleplug 低功耗蓝牙（找名字以 SD10i 开头的设备，服务 FFF0，写 FFF3，FFF2 通知）；写入排队，旋钮变化每个模块 50 ms 最多发一次，刚发过的模块 400 ms 内的回显不往界面传。
- `src/library.rs`：存在电脑里的音色（开发时在仓库根目录的 `tones.json`，release 在 exe 旁边，写不了就放 `%APPDATA%\io.github.tokinoshi.sd10icontrol`）；导入导出用 rfd 文件对话框。
- `src/ui/`：界面组件，`app.rs` 是主界面和状态；`window.rs` 让页面随窗口缩放（设计尺寸 794×444）。样式在 `src/style.css`，嵌进页面。
- `src/shape.rs`：Windows：只开一个程序，拖动时保持窗口比例。`build.rs` 把 `assets/icon.ico` 编进 exe。
- `cargo build --release` 出 `target/release/SD10iControl.exe`，不打包。
- Rust 工具链在 `E:\Software\Rust`（`RUSTUP_HOME`，`cargo` 在 `E:\Software\Rust\cargo\bin`），依赖下载在 `E:\Code\.venv\cargo`（`CARGO_HOME`）。

## 协议

| 发 | 回 | 说明 | 实测 |
| --- | --- | --- | --- |
| `00` | `01` | 型号和版本 | ✅ |
| `94` | `A1` | 当前音色（格式同预设，第 2 字节是预设号） | ✅ |
| `96 n` | `97` | 读第 n 个预设（0–39） | ✅ |
| `98 n` | | 切到第 n 个预设 | |
| `80`–`86` + 12 个 u16 大端 | 同命令 | 改模块：开关、型号、10 个值（不存盘）。0x80 单块，0x81 动态，0x82 箱头，0x83 箱体，0x84 调制，0x85 延迟，0x86 混响 | 0x82 ✅ |
| `A0` + 7 字节 | | 模块顺序，块号 1 单块 2 箱头 3 箱体 4 动态 5 调制 6 延迟 7 混响 | |
| `99 n` + 名字 20 字节 | | 把当前音色存进第 n 个预设（UTF-8，补 0） | |

预设（`97`/`A1`）：`[命令, 预设号, 名字 20 字节, 7 块 × 12 个 u16 小端（单块、箱头、箱体、动态、调制、延迟、混响）, 顺序 7 字节, 补齐]`，共 258 字节。

旋钮的存法：整数旋钮、延迟时间、预延迟存实际值；变调的音高和原声箱头的三个 dB 旋钮存 `(值 + 12) × 10`，原声箱头的中频频点存 `Hz − 200`。

## 约定

- 没实测过的命令第一次在箱头上用之前先问用户；会覆盖箱头预设的操作要先确认能恢复。
- 不加依赖、不改界面布局之前先问用户；未经允许不提交，允许时提交到 main，不加 `Co-Authored-By`。
- 改完跑 `cargo test`、`cargo build`。
