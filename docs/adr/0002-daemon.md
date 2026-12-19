# 0002 — Per-user tracker lifecycle

Use a per-user Windows executable. The native event loop owns the tray and
notifications. A dedicated worker owns probes and the SQLite writer. Exchange
commands and status with standard channels. Share database locking, retention
validation and storage maintenance with CLI tracking. Keep analytics read-only.

Pause, lock, disconnect and suspend are independent reasons. Clear held samples
on transitions. Resume with a baseline only after the last reason clears.
A disconnected controller requests shutdown. Keep the wall-clock frontier and
failed batches. Distinguish failed maintenance from uncommitted batches so
retries never replay committed seconds. Log aggregate diagnostics locally.

Validate lifecycle through deterministic collector controls, locked file-backed
SQLite, real subprocess ownership, platform adapters and interactive Windows
checks. Fakes cannot prove shell notifications or physical sleep. Record active,
idle, background and locked CPU and working sets separately. Budget gates are
mean machine CPU below 1% and mean working set below 40 MiB. Keep ETW opt-in.
