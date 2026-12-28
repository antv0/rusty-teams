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
The chat setting picks the mode for a new draft. The local draft and its undo
history remember that choice; a later settings change applies to new drafts.
Older drafts that already contain rich formatting reopen in the rich editor.

The source editor keeps whitespace and fences intact. Enter inside an open
fence inserts a newline. Inline formatting shortcuts wrap or unwrap selected
text on each line. Rich-only shortcuts such as Underline do nothing in source
mode. Preview and Send operate on a copy, including mentions and images.
Turn off “Compose messages in Markdown” in chat settings to start new drafts
in the rich editor.

Run `cargo run -p app -- --demo-light` to review the light theme and a
sample Markdown draft without signing in.
