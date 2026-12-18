<div align="center">

# BiliTicketRush

**一款简单易用的哔哩哔哩会员购自动抢票工具，基于 Rust 开发的跨平台 GUI 应用**

[![GitHub Release](https://img.shields.io/github/v/release/biliticket/bili_ticket_rush?style=flat-square&color=blue)](https://github.com/biliticket/bili_ticket_rush/releases)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-green.svg?style=flat-square)](./LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.96.0-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey?style=flat-square)](https://github.com/biliticket/bili_ticket_rush/releases)
[![GitHub Stars](https://img.shields.io/github/stars/biliticket/bili_ticket_rush?style=flat-square)](https://github.com/biliticket/bili_ticket_rush/stargazers)

**关键词**：CP31, CP33, BW, BML, 哔哩哔哩, 会员购, 自动抢票, 脚本, 抢票

[功能特点](#功能特点) • [安装指南](#安装指南) • [使用教程](#使用教程) • [常见问题](#常见问题) • [免责声明](#免责声明) • [参与贡献](#参与贡献) • [许可证](#许可证)

</div>

---

BiliTicketRush 是专为 B 站会员购票务设计的抢票辅助软件，支持多种票务类型（漫展 CP、BW、演唱会、演出等）。通过定时抢票、直接抢票与持续捡漏功能，提高您获取心仪票务的机会。

> [!IMPORTANT]
> **重要声明**：本项目仅供学习、研究与技术交流使用，严禁用于任何商业用途或违反中华人民共和国及相关地区法律法规的行为。请用户自觉遵守相关法律法规，合理使用本软件。**请于下载后 24 小时内删除。**
>
> 如本项目内容存在任何侵权、违规或不适宜公开之处，请相关权利人或监管部门通过 [Issue（议题）](https://github.com/biliticket/bili_ticket_rush/issues) 或邮箱等与我们联系，我们将在收到通知后第一时间下架或删除相关内容。

> [!CAUTION]
> **本项目作者团队未以任何形式通过本项目获利！本软件完全开源免费！！如果您是从黄牛处购买的本软件，那么您上当了！**

### 使用条款

请注意，使用本项目即代表您同意以下条款：

- 不得在国内社群明示本项目（包括 biliticket 其他项目），包括但不限于截图、链接等。
- 我们的服务是尽最大限度提供的，若您因使用本程序造成的一切经济、法律后果由您个人承担。
- 不得使用本项目以任何形式牟利。

若您违反上述条款，biliticket 有权终止对您及关联实体、账号继续提供服务。  
biliticket 有权随时修改本条款，请及时关注本页更新。

> **注意**：本项目仅供学习研究使用，请合理使用，尊重官方规则。欢迎各位大佬为本项目建言献策以及提出 PR！

---

## 功能特点

- ✅ **用户友好的图形界面**：基于 Rust + egui 构建的跨平台原生桌面应用，支持浅色 / 深色主题自适应、全中文界面与快捷键操作，易于上手。
- ✅ **双账号管理与防黄牛限制**：支持同时登录与管理最多 **2 个** B 站账号（防黄牛滥用），支持扫码、短信验证码、Cookie 三种登录方式，可按账号独立控制抢票开关，本地配置加密保存。
- ✅ **多种抢票模式与持续抢票策略**：
  - **定时抢票（推荐）**：自动读取官方开售时间，开票前 30 秒自动向 B 站服务器重校准时间，精准卡点开抢。
  - **直接抢票**：跳过倒计时立即发起下单，适合已开售项目。
  - **捡漏模式**：按设定轮询间隔持续监控回流票，支持**指定场次勾选、票价区间过滤（含一键快捷价位胶囊）与跳过关键词组合筛选**，实时预览命中票档，有票即抢。
  - **热门场次持续重试**：默认开启「持续抢票模式」，遇 `429` 限流、拥堵或库存不足持续重试，仅在抢票成功、遇到不可售/限购等致命错误、触发未知错误熔断或手动取消时停止（也可在设置中自定义有限重试上限）。
- ✅ **购票人管理与默认预填**：支持新增、查看与缓存实名观演人信息；支持按账号预设最多 **2 位默认购票人**（含一键总开关与主次顺序切换），选人页自动勾选并联动一票一证张数；同时支持非实名票联系人姓名与手机号自动预填。
- ✅ **实名 / 非实名票全支持**：完整覆盖实名制、一票一证与非实名制票务项目，支持直接粘贴完整 B 站会员购链接、`b23.tv` 分享短链或 App 分享文案自动识别项目 ID，并提供最近项目历史快捷复用。
- ✅ **风控处理与智能容错**：内置本地验证码识别与第三方打码（TTOCR）支持，具备协议错误码与高置信度业务终止识别，减少无效重试与误判丢单。
- ✅ **个人订单中心与直扫支付**：抢票成功后自动弹出带 15 分钟倒计时进度条的支付二维码弹窗；内置个人订单中心，支持按状态筛选、关键词实时搜索，并可对「待支付」订单一键重新拉取支付二维码。
- ✅ **任务监视与实时日志**：独立「监视面板」查看各账号运行中与近期任务并随时取消；左下角常驻「实时日志」入口，支持分级过滤与自动落盘保存。
- ✅ **高性能跨平台**：基于 Rust 语言开发，轻量低占用，原生支持 Windows、macOS、Linux。
- ✅ **多渠道通知提醒**：抢票成功后支持系统提示音与多渠道即时推送，涵盖 **Bark、PushPlus、方糖（Server酱）、钉钉机器人、企业微信机器人、Gotify、SMTP 邮件**。

---

## 安装指南

### 方法一：直接下载预编译版本（推荐）

1. 前往 [GitHub Releases](https://github.com/biliticket/bili_ticket_rush/releases) 页面。
2. 根据您的操作系统下载最新正式版压缩包或可执行文件（Windows / macOS / Linux）。
3. 确保电脑网络连接正常。
4. 直接运行应用程序。

### 方法二：从源码编译

确保您已安装 Rust 工具链（CI 校验锁定版本为 **Rust 1.96.0**），然后执行：

```bash
# 克隆仓库
git clone https://github.com/biliticket/bili_ticket_rush.git
cd bili_ticket_rush

# 发布模式编译
cargo build --release

# 运行（Windows）
./target/release/frontend.exe

# 运行（macOS / Linux）
./target/release/frontend
```

开发调试也可直接运行：

```bash
cargo run -p frontend
```

> **跨平台运行提示**：
> - **macOS**：通过 `.app` 启动时，配置与日志数据自动保存在 `~/Library/Application Support/BiliTicketRush`。
> - **Linux**：若设备缺少硬件 OpenGL 3.3 驱动，可设置环境变量 `BILI_FORCE_SOFTWARE_GL=1` 启用软件渲染。

---

## 使用教程

### 1. 登录账号

- 启动应用程序后，点击左侧栏的 **「账号管理」** 标签。
- 点击 **「+ 添加账号」**，支持 **B 站 App 扫码登录**、**短信验证码登录** 与 **Cookie 登录** 三种方式。
- 为防止被黄牛滥用，最多支持同时登录保存 **2 个账号**，并可通过账号卡片上的开关单独控制是否参与抢票。

### 2. 添加与预设购票人信息

- 登录成功后，在 **「账号管理」** 对应账号卡片下点击 **「添加购票人」** 填写并同步实名信息（可添加多位）。
- 您还可以在 **「设置/微调」** 或选人弹窗中为每个账号预设最多 **2 位默认购票人**，后续抢票时将自动勾选；非实名制项目的联系人姓名与手机号也可在 **「设置/微调」** 中预先填好。

### 3. 选择演出与票种

- 切换到左侧 **「开始抢票」** 标签，输入 **项目 ID** 或直接粘贴 **完整的 B 站会员购链接 / `b23.tv` 短链 / App 分享文案**（支持一键剪贴板粘贴），系统将自动解析并识别项目 ID。
- 选择参与抢票的账号与抢票模式，点击 **「开始抢票」** 进入场次与票种详情页。
- 选择目标场次和票种（未开售项目直接点击右侧对应按钮即可）。
- 勾选购票人后点击弹窗右下角的 **「确定」** 提交任务（所有弹窗均支持自由拖动和边缘缩放，如屏幕较小可向上拖动或调整窗口大小）。

### 4. 三种抢票模式说明

#### 定时抢票模式（推荐）
- 选择 **「定时抢票」** 模式，系统自动读取官方开票时间并在开票前 30 秒自动校准服务器时间。
- 选好场次、票种与购票人后提交，即可在 **「监视面板」** 查看实时倒计时与任务进度，开票瞬间自动开抢。

#### 直接抢票模式
- 选择 **「直接抢票」** 模式，跳过倒计时立即尝试下单。
- 仅建议用于 **已开售** 项目；对未开售项目使用可能触发账号风控。

#### 捡漏模式
- 选择 **「捡漏模式」**，可自由勾选**指定监控场次**（不选默认监控全部）、设置**票价区间**或点击真实票档的**快捷价位胶囊**一键锁定，并可叠加**跳过关键词**，页面实时预览命中的票档数量。
- 选择购票人后启动，系统将按设定轮询间隔持续监测命中条件的回流余票并在出现余票时立即尝试下单。

### 5. 查看订单、支付与通知

- 抢票成功后将发出声音与已配置的推送通知，并自动弹出 **支付二维码弹窗**（附 15 分钟参考倒计时与扫码提示）。
- 可在 **「账号管理」** 中点击对应账号的 **「查看订单」** 打开个人订单中心，支持按状态筛选、关键词实时搜索，以及对 **待支付订单** 一键重新拉取支付二维码。
- 请务必注意官方支付时限（通常为 15 分钟），超时订单会自动取消。

---

## 常见问题

<details open>
<summary><b>Q: 支持哪些类型的 B 站票务？</b></summary>

A: 支持 B 站会员购绝大多数票务类型，包括漫展（CP、BW 等）、演唱会、展览、话剧等实名制、一票一证和非实名制票务。

</details>

<details>
<summary><b>Q: 同一账号可以同时抢多个场次的票吗？为什么最多只能登录 2 个账号？</b></summary>

A: 同一账号可以同时创建多个抢票任务，分别针对不同场次或票种，并在「监视面板」中统一管理或随时取消。为防止软件被黄牛批量滥用，程序限制最多同时登录保存 2 个账号，如需更换请先登出已有账号。

</details>

<details>
<summary><b>Q: 热门场次频繁出现 429 限速、前方拥堵或库存不足时，抢票会自动停止吗？</b></summary>

A: 默认开启的「持续抢票模式」下，定时抢票与直接抢票遇到 `429` 限流、拥堵、网关波动或库存不足会自动持续重试，仅在抢票成功、遇到不可售/重复订单/超限购等致命错误、连续触发未知拦截熔断或您手动取消时才会停止。您也可以在「设置/微调」中关闭该开关并自定义有限重试次数（`10~2000 次`）。

</details>

<details>
<summary><b>Q: 抢票过程中遇到验证码怎么办？</b></summary>

A: 软件内置了本地验证码识别与风控处理机制（亦可在「设置/微调」中切换第三方 TTOCR 打码），大部分情况下能自动完成校验；若触发需人工介入的情况，系统会在日志与界面中给出提示。

</details>

<details>
<summary><b>Q: 在部分 Windows 及 Windows Server 系统上使用提示缺少 MSVCP140.dll 怎么办？</b></summary>

A: 这是因为系统缺少 Visual C++ 可再发行软件包。请根据系统架构下载安装：
- 32 位系统：下载并安装 [VC_redist.x86.exe](https://aka.ms/vs/17/release/vc_redist.x86.exe)
- 64 位系统：下载并安装 [VC_redist.x64.exe](https://aka.ms/vs/17/release/vc_redist.x64.exe)
- 安装完成后请重启系统。

</details>

<details>
<summary><b>Q: 安装了 VC++ 运行库后程序仍然闪退，或电脑没有独立/可用显卡怎么办？</b></summary>

A: 这种情况需要安装 Mesa3D 软件渲染器，步骤如下：
1. 参考 [这篇文章](https://zhuanlan.zhihu.com/p/666093183)。
2. 访问 [Mesa3D 发布页](https://github.com/pal1000/mesa-dist-win/releases) 下载最新的 `mesa3d-x.y.z-release-msvc.7z` 文件并解压。
3. 运行解压后的 `perappdeploy.cmd`，选择一个空文件夹作为安装路径，全程按 `y` 确认安装；请注意安装成功后会回到主界面，不要再输入路径重复安装（如果已经再次安装了，那就等它安装完吧）。
4. 运行 `systemwidedeploy.cmd`，输入数字 `1`，选择第一项，然后按回车键。
5. 完成上述步骤后，重新打开应用程序即可正常运行。

</details>

<details>
<summary><b>Q: 为什么我看不到日志信息？日志文件保存在哪里？</b></summary>

A: 随时点击左侧栏底部的 **「实时日志」** 快捷按钮即可打开日志窗口（支持按成功 / 警告 / 错误等分类筛选）。程序会自动根据构建模式控制日志级别（Debug 模式输出详细调试日志，Release 模式默认输出 `INFO` 及以上日志），同时所有日志都会自动写入数据目录下的 `Log/` 文件夹中便于排查。

</details>

---

## 免责声明

1. **本软件仅供学习、研究与技术交流使用**，不得用于商业用途。
2. 使用本软件造成的任何问题由用户自行承担，与开发者无关。
3. 您应当遵守并了解所在国家或地区的法律法规，若在使用本软件时出现与相关法律法规冲突的行为，请立即停止使用。
4. 任何用户若利用本软件进行攻击、破坏计算机信息系统、非法获取他人信息或任何其他违法活动，本软件开发者概不负责，亦不提供任何帮助。
5. **如有任何内容涉嫌侵权、违反法律法规或不适宜公开，请及时通过 [Issue](https://github.com/biliticket/bili_ticket_rush/issues) 或邮箱联系我们，我们将在收到通知后第一时间处理或下架相关内容。**

---

## 参与贡献

欢迎各位大佬为本项目建言献策、反馈 Bug 以及提交 Pull Request！

- **提交问题或建议**：请前往 [GitHub Issues](https://github.com/biliticket/bili_ticket_rush/issues/new/choose)，按场景选择对应的表单模板（**Bug 反馈** / **新错误码上报** / **功能建议**），并务必对日志与截图中的个人隐私信息进行脱敏。
- **提交代码 PR**：
  1. Fork 本仓库并从 `main` 分支拉取您的特性或修复分支。
  2. 完成修改后，请确保本地执行 `cargo test --workspace` 与 `cargo check --workspace` 全部通过。
  3. 提交代码前请务必确认未混入个人配置（`config`）、Cookie、订单号、UID 或本地日志文件。
  4. 提交 Pull Request 并简要说明改动内容与验证方式。

---

## 许可证

本项目基于 [GNU General Public License v3.0 (GPL-3.0)](./LICENSE) 开源协议发布。使用、修改或分发本项目时，请严格遵守 GPL-3.0 协议条款以及本页上方的使用条款与免责声明。

---

## Star History

<a href="https://www.star-history.com/#biliticket/bili_ticket_rush&Date">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=biliticket/bili_ticket_rush&type=Date&theme=dark" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=biliticket/bili_ticket_rush&type=Date" />
   <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=biliticket/bili_ticket_rush&type=Date" />
 </picture>
</a>
