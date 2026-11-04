//! writer の起動。中身は `lib.rs`(1つのウィンドウに載せるため切り出した)。

fn main() {
    book::locale_fmt::set_system_locale_from_env();
    writer::run();
}
