# Серое пятно старого размера после увеличения окна (0.14.5)

Status: done, 2026-12-27. Баг из отчёта пользователя 2026-12-27; выпущен
в tking 0.14.5 (ADR 0031).

## 1. Серое пятно в старом размере окна — сделано 2026-12-27

- Симптом. Маленькое окно (420×300) растягивается до 1000×700 — внутри
  остаётся прямоугольник старого размера: при `background-opacity = 0.94`
  он серый, (43,43,58) против (29,29,44) у остального окна.
- Воспроизведение. `tking-gui.exe` с `background-opacity = 0.94`,
  `background-blur = true`, тема catppuccin-mocha; окно 420×300 → 1000×700
  (`SetWindowPos`). Пятно не зависит от blur (с `background-blur = false`
  тоже есть), не снимается повторным `DwmEnableBlurBehindWindow` (пустой
  регион, регион 5000×5000, acrylic-accent) и появляется только при
  увеличении окна сверх прежнего размера.
- Причина. У окна была GDI redirection surface (без
  `WS_EX_NOREDIRECTIONBITMAP`): при увеличении Windows копирует её старое
  содержимое в новую поверхность, а она белая — winit не обрабатывает
  `WM_ERASEBKGND`/`WM_PAINT`, приложение рисует только через
  DirectComposition. `PrintWindow(hwnd, hdc, 0)` показывает белый
  прямоугольник на месте старого окна, при `background-opacity = 0.0` он
  виден как (255,255,255). `DwmEnableBlurBehindWindow` с полным регионом
  держал окно прозрачным, пока размер не менялся; после увеличения старая
  область перестаёт быть стеклом и показывает белую поверхность.
- Исправление. Окно создаётся с `with_no_redirection_bitmap(true)`
  (`crates/app/src/app.rs`): redirection surface нет, прозрачность даёт
  premultiplied alpha свопчейна. `titlebar::set_blur` вместо
  `DwmEnableBlurBehindWindow` (с `WS_EX_NOREDIRECTIONBITMAP` он делает окно
  непрозрачным) ставит системный backdrop
  `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW` (Win11 22H2+),
  `DWMSBT_NONE` при `background-blur = false`; на resize вызов больше не
  нужен. Тень (`DwmExtendFrameIntoClientArea`) и скруглённые углы с
  `WS_EX_NOREDIRECTIONBITMAP` работают.
- Приёмка. 420×300 → 1000×700 → 1936×1048: пятна нет, контент, прозрачность,
  тень и скругления на месте; с blur и без.
- Проверка. Реальное окно (debug и release), `SetWindowPos` + снимок экрана
  в 420×300, 1000×700 и 1936×1048: все пробы цвета окна одинаковые
  (33,33,48) с `background-blur = true`, пятна (43,43,58) нет; угол (0,0)
  вне скругления, под окном градиент тени. `cargo test --workspace` —
  371 passed, 0 failed, 2 ignored; `cargo fmt --all --check` и
  `cargo clippy --workspace --all-targets -- -D warnings` зелёные.

## Порядок

1 → релиз (tking patch `0.14.5`, ADR 0031) — сделан 2026-12-27: коммиты
`2048904` (фикс) и `e82ea42` (`chore: release 0.14.5`), тег `v0.14.5`.
Пункт — отдельная сессия с commit/push и обновлением
`docs/state.md`/`docs/history.md`.
