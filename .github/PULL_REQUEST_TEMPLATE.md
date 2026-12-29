Advertising, commercial promotion, and traffic solicitation are prohibited in PRs
and Issues. Business requests must go through the email in the
[contribution policy](https://github.com/Kuddev/pebrel/blob/main/CONTRIBUTING.md#commercial-promotion-policy).
PRs or Issues containing unauthorized promotion will be closed directly.
严禁利用 PR 或 Issue 推广、引流，未经授权的推广将直接关闭；商业需求请通过贡献指南中的邮箱沟通，已获批准的赞助按批准范围处理。

## Result / 用户结果

What changes for users? Link the relevant issue; do not claim unfinished work.

## Design / 设计边界

- Responsibility and affected modules:
- Why this belongs here; interfaces that remain unchanged:
- Dependency, data-format, threading, or lifetime changes (ADR if applicable):
- Compatibility and migration/fallback behavior:

## Evidence / 验证依据

- Commands and actual results (include unrun checks):
- Regression tests: what fails before the fix?
- UI changes: screenshots, long translations, keyboard access, DPI checks:
- Hot-path changes: allocation/work/load measurements, where applicable:

## Client coverage / 各端影响与验证

Complete every desktop row. For remote contract changes (including terminal
input, screen updates or the mobile bridge), also complete Android and iOS.
Record the impact, status and evidence for each client. Use `N/A` only with a
reason. Mark skipped checks `not run` and outstanding hardware checks
`device pending`, even if compilation or automated tests passed.

桌面三端逐行填写。涉及远程协议时，另填 Android 和 iOS。未运行、待真机验证和不适用须分开记录。

| Client / 客户端 | Impact / 影响 | Status / 状态 | Evidence (command and result, CI job or device) or N/A reason / 证据或不适用原因 |
| --- | --- | --- | --- |
| Windows | | | |
| macOS | | | |
| Linux | | | |
| Android | | | |
| iOS | | | |

## Required Review / 必须确认

- [ ] I followed `CONTRIBUTING.md`, `docs/architecture.md`, and `docs/project-constraints.md`.
- [ ] I split responsibilities, not arbitrary line ranges; no duplicate behavior authority was added.
- [ ] `python3 scripts/check_architecture.py --base <PR-base-commit>` passes; budgets were not inflated to fit the change.
- [ ] Tests cover success and failure; platform/feature coverage limitations are stated.
- [ ] New messages use typed i18n IDs and matching placeholders; untranslated content has an explicit fallback.
- [ ] Governance changes include a counterexample, corrected contract, tests, and a maintainer-reviewed decision.

Checkboxes explain the review; they do not replace CI or maintainer approval.
