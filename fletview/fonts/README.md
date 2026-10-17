# Flet のアイコンの書体

`officework/src/flet.rs` が、Flet の画面側として起動したときに登録します。

- `MaterialIcons-Regular.otf` — Flutter の Material Icons の書体。作者は Google。
  免許は CC BY 4.0(`MaterialIcons_LICENSE.txt`)です。Flutter 3.44.4 の
  `bin/cache/artifacts/material_fonts/` から写しました。Flet 1.0.4 のデスクトップの
  client が持つ物と同じファイルです。発注者の決めで同梱します(2026-10-17)。
  配るときは、作者と免許の表示が要ります(`NOTICE.md`)。
- 番号から字への表は `fletview/src/material_icons.rs` で、`tools/gen_flet_icons.py` が
  作ります。
