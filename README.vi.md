<div align="center">

  <img src="https://github.com/loco-rs/loco/assets/83390/992d215a-3cd3-42ee-a1c7-de9fd25a5bac"/>

  <h1>Chào mừng đến với Loco</h1>

  <h3>
  <!-- <snip id="description" inject_from="yaml"> -->
🚂 Loco là Rust on Rails.
<!--</snip> -->
  </h3>

  [![crate](https://img.shields.io/crates/v/loco-rs.svg)](https://crates.io/crates/loco-rs)
  [![docs](https://docs.rs/loco-rs/badge.svg)](https://docs.rs/loco-rs)
  [![Discord channel](https://img.shields.io/badge/discord-Join-us)](https://discord.gg/fTvyBzwKS8)

</div>


[English](./README.md) · [中文](./README-zh_CN.md) · [Français](./README.fr.md) · [Portuguese (Brazil)](./README-pt_BR.md) ・ [日本語](./README.ja.md) · [한국어](./README.ko.md) · [Русский](./README.ru.md) · [Español](./README.es.md) · Vietnamese · [العربية](./README.ar.md) · [Bahasa Indonesia](./README.id.md)


## Loco là gì?

`Loco` lấy cảm hứng mạnh mẽ từ Rails. Nếu bạn đã biết cả Rails và Rust, bạn sẽ thấy quen thuộc ngay. Nếu bạn chỉ biết Rails và mới làm quen với Rust, bạn sẽ thấy Loco rất dễ tiếp cận. Bạn không cần phải biết Rails trước để dùng Loco.

Để tìm hiểu sâu hơn về cách Loco hoạt động, bao gồm hướng dẫn chi tiết, ví dụ và API reference, hãy xem [trang tài liệu](https://loco.rs) của chúng tôi.

## Tính năng của Loco

* `Convention over Configuration:` Tương tự Ruby on Rails, Loco hướng đến sự đơn giản và năng suất bằng cách giảm thiểu boilerplate code. Framework dùng các giá trị mặc định hợp lý, giúp developer tập trung vào business logic thay vì mất thời gian cho phần cấu hình.

* `Rapid Development:` Hướng đến năng suất cao cho developer, thiết kế của Loco tập trung vào việc giảm boilerplate code và cung cấp các API trực quan, giúp developer lặp nhanh, xây dựng prototype với ít công sức nhất.

* `ORM Integration:` Mô hình hóa nghiệp vụ bằng các Entity mạnh mẽ, không cần phải viết SQL. Bạn có thể định nghĩa quan hệ (relationships), validation và custom logic ngay trên Entity, giúp code dễ bảo trì và mở rộng hơn.

* `Controllers:` Xử lý các parameter, body và validation của web request, đồng thời render response phù hợp với từng loại nội dung. Loco dùng Axum để có hiệu năng tốt nhất, đơn giản và dễ mở rộng. Controllers cũng giúp bạn dễ dàng xây dựng middleware, dùng để thêm các logic như authentication, logging hoặc error handling trước khi request được chuyển đến controller action chính.

* `Views:` Loco có thể tích hợp với các template engine để tạo nội dung HTML động từ template.

* `Background Jobs:` Xử lý các tác vụ tốn nhiều tài nguyên tính toán hoặc I/O ở background thông qua queue dùng Redis, hoặc bằng thread. Để triển khai một worker, bạn chỉ cần implement hàm `perform` cho trait `Worker`.

* `Scheduler:` Đơn giản hóa hệ thống crontab truyền thống vốn thường cồng kềnh, giúp việc lên lịch cho task hoặc shell script trở nên dễ dàng và gọn gàng hơn.

* `Mailers:` Mailer gửi email ở background, dùng hạ tầng background worker có sẵn của Loco. Mọi thứ diễn ra liền mạch với bạn.

* `Storage:` Loco Storage hỗ trợ làm việc với file thông qua nhiều thao tác. Storage có thể nằm trong memory, trên disk hoặc dùng các cloud service như AWS S3, GCP và Azure.

* `Cache:` Loco cung cấp một cache layer để cải thiện hiệu năng ứng dụng bằng cách lưu trữ những dữ liệu được truy cập thường xuyên.

Để xem thêm các tính năng của Loco, hãy xem [trang tài liệu](https://loco.rs/docs/getting-started/tour/) của chúng tôi.




## Bắt đầu
<!-- <snip id="quick-installation-command" inject_from="yaml" template="sh"> -->
```sh
cargo install loco
cargo install sea-orm-cli # Chỉ khi cần DB
```
<!-- </snip> -->

Bây giờ bạn có thể tạo ứng dụng mới (chọn ứng dụng "`SaaS`").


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

Bây giờ hãy `cd` vào thư mục `myapp` và khởi động ứng dụng:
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

## Được xây dựng bằng Loco

* [SpectralOps](https://spectralops.io) - nhiều dịch vụ được xây dựng bằng Loco
  framework
* [Nativish](https://nativi.sh) - backend của ứng dụng được xây dựng bằng Loco framework

## Contributors ✨

Cảm ơn những người tuyệt vời này:

<a href="https://github.com/loco-rs/loco/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=loco-rs/loco" />
</a>
