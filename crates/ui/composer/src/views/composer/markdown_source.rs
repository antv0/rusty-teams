use app_ui_kit::render::{layout_message_blocks, render_blocks_with_images};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use std::ops::Range;
use teams_core::{Draft, Edit, LineKind, MarkKind, apply_mentions, html_to_spans, map_offset};

use super::{Composer, DraftMode, FormatButton, StepKind};
use crate::i18n::tr;
use crate::outgoing::{OutgoingImage, local_image_index};
use crate::remote_image::image_source;
use crate::theme;
use crate::views::attachment_tray::preview_size;

const FORMATS: &[(FormatButton, &str, &str)] = &[
    (FormatButton::Bold, "**", "**"),
    (FormatButton::Italic, "_", "_"),
    (FormatButton::Strike, "~~", "~~"),
    (FormatButton::Link, "[", "](https://)"),
    (FormatButton::Code, "`", "`"),
    (FormatButton::ParagraphStyle, "## ", ""),
    (FormatButton::Bulleted, "- ", ""),
    (FormatButton::Numbered, "1. ", ""),
    (FormatButton::Quote, "> ", ""),
    (FormatButton::CodeBlock, "```\n", "\n```"),
];

pub(super) fn is_source(draft: &Draft) -> bool {
    draft
        .marks()
        .iter()
        .all(|mark| matches!(mark.kind, MarkKind::CustomEmoji(_)))
        && draft.lines().iter().all(|kind| *kind == LineKind::Text)
}

/// Prefixes are edited before the content, including for a partial selection.
/// A selection ending at the start of the next line doesn't include that line.
fn line_edits(text: &str, range: &Range<usize>, prefix: &str) -> Vec<Edit> {
    let first = text[..range.start].rfind('\n').map_or(0, |at| at + 1);
    let lines = std::iter::once(first).chain(
        text[first..range.end]
            .match_indices('\n')
            .map(|(at, _)| first + at + 1)
            .filter(|&at| at < range.end),
    );
    let heading = prefix.is_empty() || prefix.starts_with('#');
    let mut edits = Vec::new();
    for at in lines {
        let line = &text[at..];
        let content = line.trim_start_matches([' ', '\t']);
        let start = at + line.len() - content.len();
        let old = if heading {
            let hashes = content.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes) && content[hashes..].starts_with(' ') {
                hashes + 1
            } else {
                0
            }
        } else if content.starts_with(prefix) {
            prefix.len()
        } else {
            0
        };
        edits.push((start..start + old, prefix.to_owned()));
    }
    let remove = !heading && edits.iter().all(|(range, _)| !range.is_empty());
    if remove {
        for (_, replacement) in &mut edits {
            replacement.clear();
        }
    }
    edits.retain(|(range, replacement)| &text[range.clone()] != replacement);
    edits
}

/// The Teams Markdown parser handles inline marks one line at a time and
/// requires non-whitespace at both ends. Don't wrap a trailing space or LF.
fn inline_edits(text: &str, range: Range<usize>, marker: &str) -> (Vec<Edit>, Range<usize>) {
    if range.is_empty() {
        return wrap(text, range, marker, marker);
    }
    let multiline = text[range.clone()].contains('\n');
    let mut at = range.start;
    let mut edits = Vec::new();
    let mut selection = range.clone();
    for line in text[range.clone()].split('\n') {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let start = at + line.len() - line.trim_start().len();
            let end = start + trimmed.len();
            let (change, selected) = wrap(text, start..end, marker, marker);
            selection = selected;
            edits.extend(change);
        }
        at += line.len() + 1;
    }
    if multiline {
        // Include both delimiters of each line in the selection for the next toggle.
        selection = range
            .start
            .min(edits.first().map_or(range.start, |(r, _)| r.start))
            ..map_offset(&edits, range.end);
    }
    (edits, selection)
}

/// Keep the content selected, so a second press removes the same delimiters.
fn wrap(text: &str, range: Range<usize>, prefix: &str, suffix: &str) -> (Vec<Edit>, Range<usize>) {
    let (start, end) = (range.start, range.end);
    let is_link = prefix == "[";
    let inside = &text[range.clone()];
    if !is_link && text[..start].ends_with(prefix) && text[end..].starts_with(suffix) {
        return (
            vec![
                (start - prefix.len()..start, String::new()),
                (end..end + suffix.len(), String::new()),
            ],
            start - prefix.len()..end - prefix.len(),
        );
    }
    if !is_link
        && inside.len() >= prefix.len() + suffix.len()
        && inside.starts_with(prefix)
        && inside.ends_with(suffix)
    {
        return (
            vec![
                (start..start + prefix.len(), String::new()),
                (end - suffix.len()..end, String::new()),
            ],
            start..end - prefix.len() - suffix.len(),
        );
    }
    let block = prefix == "```\n";
    let prefix = if block && start > 0 && !text[..start].ends_with('\n') {
        "\n```\n"
    } else {
        prefix
    };
    let suffix = if block && end < text.len() && !text[end..].starts_with('\n') {
        "\n```\n"
    } else {
        suffix
    };
    let selected = start + prefix.len()..end + prefix.len();
    if range.is_empty() {
        return (vec![(range, format!("{prefix}{suffix}"))], selected);
    }
    let selected = if is_link {
        selected.end + 2..selected.end + suffix.len() - 1
    } else {
        selected
    };
    (
        vec![
            (start..start, prefix.to_owned()),
            (end..end, suffix.to_owned()),
        ],
        selected,
    )
}

impl Composer {
    pub(super) fn default_draft_mode(&self, cx: &App) -> DraftMode {
        if self.app.read(cx).markdown_mode {
            DraftMode::Markdown
        } else {
            DraftMode::Rich
        }
    }

    pub fn draft_mode(&self, cx: &App) -> DraftMode {
        self.pinned_mode
            .unwrap_or_else(|| self.default_draft_mode(cx))
    }

    pub(super) fn markdown_source(&self, cx: &App) -> bool {
        self.editing.is_none() && self.draft_mode(cx) == DraftMode::Markdown
    }

    /// Upstream preserves existing rich formatting and parses only the changed span on save.
    pub(super) fn markdown_edit(&self, cx: &App) -> bool {
        self.editing.is_some() && self.app.read(cx).markdown_mode
    }

    pub(super) fn in_composer_code(&self, cursor: usize, cx: &App) -> bool {
        if self.markdown_source(cx) {
            self.draft.in_markdown_code(cursor)
        } else {
            self.draft.in_code(cursor)
        }
    }

    pub(super) fn markdown_heading(
        &mut self,
        level: Option<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prefix = match level {
            Some(1) => "# ",
            Some(2) => "## ",
            Some(3) => "### ",
            _ => "",
        };
        self.prefix_markdown_lines(prefix, window, cx);
    }

    fn prefix_markdown_lines(&mut self, prefix: &str, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection(cx);
        let edits = line_edits(&self.input.read(cx).value(), &range, prefix);
        let selection = map_offset(&edits, range.start)..map_offset(&edits, range.end);
        self.apply_markdown(edits, selection, window, cx);
    }

    pub(super) fn insert_markdown(
        &mut self,
        button: FormatButton,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(&(_, before, after)) = FORMATS.iter().find(|entry| entry.0 == button) else {
            return;
        };
        if after.is_empty() {
            self.prefix_markdown_lines(before, window, cx);
            return;
        }
        let range = self.mention_format_range(self.selection(cx), cx);
        if matches!(
            button,
            FormatButton::Link | FormatButton::Code | FormatButton::CodeBlock
        ) && self.mention_touches(&range, cx)
        {
            return;
        }
        let value = self.input.read(cx).value();
        let (edits, selection) = if before == after {
            inline_edits(&value, range, before)
        } else {
            wrap(&value, range, before, after)
        };
        self.apply_markdown(edits, selection, window, cx);
    }

    fn apply_markdown(
        &mut self,
        edits: Vec<Edit>,
        selection: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if edits.is_empty() || self.input.read(cx).value().as_ref() != self.draft.text() {
            return;
        }
        // Insert around the selection rather than replacing tokens inside it.
        for (range, text) in edits.iter().rev() {
            self.draft.replace(range.clone(), text);
        }
        self.draft.take_edits();
        self.apply_to_input(edits, selection, window, cx);
        self.record(StepKind::Other, cx);
        self.schedule_draft_save(cx);
        self.focus(window, cx);
        cx.notify();
    }

    pub(super) fn render_markdown_format(&self, cx: &mut Context<Self>) -> Div {
        h_flex()
            .flex_wrap()
            .gap(px(2.))
            .children(FORMATS.iter().map(|&(button, prefix, _)| {
                let label = if button == FormatButton::ParagraphStyle {
                    tr("composer.format.style_heading_2")
                } else {
                    button.menu_label()
                };
                markdown_button(prefix, label)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.press_format(button, window, cx);
                    }))
            }))
    }

    pub(super) fn render_markdown_preview(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.markdown_source(cx) || self.input.read(cx).value().trim().is_empty() {
            return None;
        }
        let toggle = markdown_button(
            "markdown-preview",
            tr(if self.markdown_preview {
                "composer.hide_preview"
            } else {
                "common.preview"
            }),
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.markdown_preview = !this.markdown_preview;
            this.focus(window, cx);
            cx.notify();
        }));
        let body = self.markdown_preview.then(|| {
            let outgoing = self.compose(cx);
            let (html, _) = apply_mentions(&outgoing.html(), &outgoing.mentions);
            let blocks = layout_message_blocks(&html_to_spans(&html));
            let preview = |url: &str, _: &str| preview_image(url, &outgoing.images);
            div()
                .id("composer-markdown-preview")
                .w_full()
                .max_h(px(180.))
                .overflow_y_scroll()
                .px_3()
                .py_2()
                .bg(theme::surface())
                .rounded(px(6.))
                .text_color(theme::text())
                .child(render_blocks_with_images(
                    &blocks,
                    "composer-markdown-preview",
                    false,
                    None,
                    cx,
                    &preview,
                ))
        });
        Some(
            v_flex()
                .w_full()
                .items_start()
                .px_2()
                .pt_2()
                .child(toggle)
                .children(body),
        )
    }
}

fn preview_image(url: &str, images: &[OutgoingImage]) -> Option<AnyElement> {
    let (source, size) = if let Some(index) = local_image_index(url) {
        let inline = images
            .iter()
            .filter_map(|image| match image {
                OutgoingImage::Inline(inline) => Some(inline),
                _ => None,
            })
            .nth(index)?;
        (ImageSource::from(inline.image.clone()), inline.dimensions)
    } else {
        let remote = images.iter().find_map(|image| match image {
            OutgoingImage::Remote(remote) if remote.url == url => Some(remote),
            _ => None,
        })?;
        (
            image_source(&remote.url),
            Some((remote.width, remote.height)),
        )
    };
    let (width, height) = preview_size(size, 360.);
    Some(
        img(source)
            .w(px(width))
            .max_w_full()
            .h(px(height))
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
    )
}

fn markdown_button(id: &'static str, label: String) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_2()
        .py_1()
        .rounded(px(4.))
        .text_size(px(12.))
        .text_color(theme::text_muted())
        .cursor_pointer()
        .hover(|button| button.bg(theme::popup_hover()).text_color(theme::text()))
        .child(label)
}
