 <div align="center">

   <img src="https://github.com/loco-rs/loco/assets/83390/992d215a-3cd3-42ee-a1c7-de9fd25a5bac"/>

   <h1>欢迎来到 Loco</h1>

   <h3>
   <!-- <snip id="description" inject_from="yaml"> -->
🚂 Loco is Rust on Rails.
<!--</snip> -->
   </h3>

   [![crate](https://img.shields.io/crates/v/loco-rs.svg)](https://crates.io/crates/loco-rs)
   [![docs](https://docs.rs/loco-rs/badge.svg)](https://docs.rs/loco-rs)
   [![Discord channel](https://img.shields.io/badge/discord-Join-us)](https://discord.gg/fTvyBzwKS8)

 </div>

[English](./README.md) · 中文 · [Français](./README.fr.md) · [Portuguese (Brazil)](./README-pt_BR.md) ・ [日本語](./README.ja.md) · [한국어](./README.ko.md) · [Русский](./README.ru.md) · [Español](./README.es.md) · [Vietnamese](./README.vi.md) · [العربية](./README.ar.md) · [Bahasa Indonesia](./README.id.md)

## 什么是 Loco？

`Loco` 深受 Rails 启发。如果你熟悉 Rails 和 Rust，会感到非常亲切；如果你只了解 Rails、刚接触 Rust，也会觉得 Loco 耳目一新。你不需要事先了解 Rails 就能使用 Loco。

想深入了解 Loco 的工作原理，包括详细指南、示例和 API Reference，请访问我们的[文档网站](https://loco.rs)。

## Loco 的特性

* `Convention over Configuration：` 与 Ruby on Rails 类似，Loco 强调简洁与开发效率，通过减少 Boilerplate Code 来降低开发成本。它提供合理的默认配置，让开发者专注于编写 Business Logic，而不是把时间花在配置上。

* `Rapid Development：` 以提升 Developer Productivity 为目标，Loco 通过减少 Boilerplate Code 并提供直观的 API，让开发者能够快速迭代，用更少的工作量构建 Prototype。

* `ORM Integration：` 使用功能完善的 Entity 描述业务，无需编写 SQL。你可以直接在 Entity 上定义 Relationships、Validations 和 Custom Logic，让代码更易于维护和扩展。

* `Controllers：` 处理 Web Request 的 Parameters、Body 和 Validation，并根据内容类型渲染合适的 Response。Loco 基于 Axum，在性能、简洁性和可扩展性上都有出色表现。Controllers 还能让你轻松编写 Middleware，在请求到达主要的 Controller Action 之前，加入 Authentication、Logging 或 Error Handling 等逻辑。

* `Views：` Loco 可以与 Template Engine 集成，通过模板生成动态 HTML 内容。

* `Background Jobs：` 通过基于 Redis 的 Queue 或 Threads，在后台执行计算密集型或 I/O 密集型任务。实现一个 Worker 很简单，只需为 `Worker` Trait 实现 `perform` 函数。

* `Scheduler：` 简化传统而繁琐的 crontab 系统，让定时执行 Task 或 Shell Script 更简单、更优雅。

* `Mailers：` Mailer 复用 Loco 现有的 Background Worker 基础设施，在后台发送邮件，整个过程无需额外处理。

* `Storage：` Loco Storage 提供多种文件操作，简化文件处理。文件可以存储在 Memory 或 Disk 中，也可以使用 AWS S3、GCP 和 Azure 等云服务。

* `Cache：` Loco 提供 Cache Layer，通过缓存频繁访问的数据来提升应用性能。

了解 Loco 的更多特性，请访问我们的[文档网站](https://loco.rs/docs/getting-started/tour/)。

## 快速开始
<!-- <snip id="quick-installation-command" inject_from="yaml" template="sh"> -->
```sh
cargo install loco
cargo install sea-orm-cli # Only when DB is needed
```
<!-- </snip> -->

现在可以创建新应用了（选择“`SaaS` 应用”）。

<!-- <snip id="loco-cli-new-from-template" inject_from="yaml" template="sh"> -->
```sh
❯ loco new
✔ ❯ App name? · myapp
✔ ❯ What would you like to build? · Saas App with client side rendering
✔ ❯ Select a DB Provider · Sqlite
✔ ❯ Select your background worker type · Async (in-process tokio async tasks)

🚂 Loco app generated successfully in:
myapp/

- assets: You've selected `clientside` for your asset serving configuration.

Next step, build your frontend:
  $ cd frontend/
  $ npm install && npm run build
```
<!-- </snip> -->

现在进入 `myapp` 目录并启动应用：
<!-- <snip id="starting-the-server-command-with-output" inject_from="yaml" template="sh"> -->
```sh
$ cargo loco start

                      ▄     ▀
                                ▀  ▄
                  ▄       ▀     ▄  ▄ ▄▀
                                    ▄ ▀▄▄
                        ▄     ▀    ▀  ▀▄▀█▄
                                          ▀█▄
▄▄▄▄▄▄▄  ▄▄▄▄▄▄▄▄▄   ▄▄▄▄▄▄▄▄▄▄▄ ▄▄▄▄▄▄▄▄▄ ▀▀█
██████  █████   ███ █████   ███ █████   ███ ▀█
██████  █████   ███ █████   ▀▀▀ █████   ███ ▄█▄
██████  █████   ███ █████       █████   ███ ████▄
██████  █████   ███ █████   ▄▄▄ █████   ███ █████
██████  █████   ███  ████   ███ █████   ███ ████▀
  ▀▀▀██▄ ▀▀▀▀▀▀▀▀▀▀  ▀▀▀▀▀▀▀▀▀▀  ▀▀▀▀▀▀▀▀▀▀ ██▀
      ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀
                https://loco.rs

listening on port 5150
```
<!-- </snip> -->

## 使用 Loco 构建的项目

* [SpectralOps](https://spectralops.io) - 多项服务基于 Loco Framework 构建
* [Nativish](https://nativi.sh) - 应用 Backend 基于 Loco Framework 构建

## 贡献者 ✨

感谢这些优秀的贡献者：

<a href="https://github.com/loco-rs/loco/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=loco-rs/loco" />
</a>
