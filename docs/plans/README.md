# Планы tking

Индекс планов. Статус — кратко; подробности в самом плане, закрытие
милстоунов и доказательства — в [ROADMAP](../ROADMAP.md) и
[history](../history.md).

| План | Статус | Что это |
|---|---|---|
| [glass-ui.md](glass-ui.md) | done | M21 — Glass UI: шапка, тема, рабочая область, диалоги, отключаемые анимации; выпущен tking 0.15.0 |
| [bugfix-0.14.5.md](bugfix-0.14.5.md) | done | серое пятно старого размера после увеличения окна: `with_no_redirection_bitmap` + системный backdrop (ADR 0031); выпущен в tking 0.14.5 |
| [bugfix-0.14.4.md](bugfix-0.14.4.md) | done | фиксы окна и агента: (1) окно сворачивается при перетаскивании, (2) агент занимает часть экрана, (3) скролл чата в агенте; 1 фикс — 1 сессия; выпущены в tking 0.14.4 и agent 0.11.2 |
| [integration-regression.md](integration-regression.md) | done | Windows-регресс: все 56 сценариев матрицы закрыты; M20 закрыт, приёмка и полный набор на `main` зелёные, черновик и публикация исполнены на 0.14.3 (ADR 0030) |
| [review-0.14.md](review-0.14.md) | done | ревью 0.14.0: п. 1–7 в 0.14.1; «Спорные решения» открыты |
| [agent-mode.md](agent-mode.md) | done | agent fullscreen (1B, 0.13.0) и agent-mode в панели (2A, tking 0.14.0 / agent 0.11.1) |
| [ghostty-parity.md](ghostty-parity.md) | superseded | срез пробелов к Ghostty на 2026-12-12; закрыт M8–M15, остаток — в ROADMAP |

## Закрытые милстоуны

Планы M5–M15 закрыты ([ROADMAP](../ROADMAP.md), [history](../history.md)):
[m5](m5.md), [m6](m6.md), [m7](m7.md),
[m8-window-chrome](m8-window-chrome.md), [m9](m9.md), [m10](m10.md),
[m11](m11.md), [m12](m12.md), [m13](m13.md), [m14](m14.md),
[m15](m15.md).

## Планы в других репозиториях

Планами `tking-agent` владеет
[boeing240/tking-agent/docs/plans](https://github.com/boeing240/tking-agent/tree/main/docs/plans):
`agent-capabilities`, `agent-0.2`, `agent-next`, `agent-0.8`,
`module-split`, `pinned-input` и компаньон `agent-mode` к плану tking.
