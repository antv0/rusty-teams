---
status: accepted
date: 2026-12-15
---

# Markdown-first composer in the fork

The fork defaults to visible Markdown source for new messages. The format bar
inserts syntax, drafts keep that source, and the optional preview uses the
same mention-aware conversion as Send. This keeps Markdown editable across
chat switches without introducing a second parser or a new message format.
Editing existing rich messages still uses the rich composer so existing
formatting is preserved. These local UI changes intentionally differ from Teams.
Turn off “Compose messages in Markdown” in chat settings to use the rich editor
for new messages too.

Run `cargo run -p app -- --demo-light` to review the light theme and a
sample Markdown draft without signing in.
