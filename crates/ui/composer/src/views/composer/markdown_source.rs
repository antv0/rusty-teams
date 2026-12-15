use app_ui_kit::render::{layout_blocks, render_blocks, strip_image_placeholders};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use teams_core::{LineKind, MarkKind, html_to_spans};

use super::{Composer, FormatButton, StepKind};
use crate::i18n::tr;
use crate::theme;

const FORMATS: &[(FormatButton, &str, &str)] = &[
    (FormatButton::Bold, "**", "**"),
    (FormatButton::Italic, "*", "*"),
    (FormatButton::Strike, "~~", "~~"),
    (FormatButton::Link, "[", "](https://)"),
    (FormatButton::Code, "`", "`"),
    (FormatButton::ParagraphStyle, "## ", ""),
    (FormatButton::Bulleted, "- ", ""),
    (FormatButton::Numbered, "1. ", ""),
    (FormatButton::Quote, "> ", ""),
    (FormatButton::CodeBlock, "```\n", "\n```"),
];

impl Composer {
    pub(super) fn markdown_source(&self, cx: &App) -> bool {
        self.app.read(cx).markdown_mode
            && self.editing.is_none()
            && self
                .draft
                .marks()
                .iter()
                .all(|mark| matches!(mark.kind, MarkKind::CustomEmoji(_)))
            && self
                .draft
                .lines()
                .iter()
                .all(|kind| *kind == LineKind::Text)
    }

    pub(super) fn insert_markdown(
        &mut self,
        button: FormatButton,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(&(_, before, after)) = FORMATS.iter().find(|entry| entry.0 == button) else {
            return false;
        };
        let range = self.mention_format_range(self.selection(cx), cx);
        if matches!(
            button,
            FormatButton::Link | FormatButton::Code | FormatButton::CodeBlock
        ) && self.mention_touches(&range, cx)
        {
            return true;
        }
        let value = self.input.read(cx).value();
        let line = value[..range.start].rfind('\n').map_or(0, |at| at + 1);
        let offsets =
            match button {
                FormatButton::ParagraphStyle => vec![line],
                FormatButton::Bulleted | FormatButton::Numbered | FormatButton::Quote => {
                    let mut offsets = vec![line];
                    offsets.extend(value[line..range.end].match_indices('\n').filter_map(
                        |(at, _)| (line + at + 1 < range.end).then_some(line + at + 1),
                    ));
                    offsets
                }
                _ => vec![range.start],
            };
        let prefix = if button == FormatButton::CodeBlock && range.start != line {
            "\n```\n"
        } else {
            before
        };
        let suffix = if button == FormatButton::CodeBlock
            && value
                .as_bytes()
                .get(range.end)
                .is_some_and(|byte| *byte != b'\n')
        {
            "\n```\n"
        } else {
            after
        };
        let start = range.start + prefix.len();
        let end = range.end + offsets.len() * prefix.len();
        let selection = if button == FormatButton::Link && !range.is_empty() {
            end + 2..end + suffix.len() - 1
        } else {
            start..end
        };
        let mut edits = Vec::new();
        if range.is_empty() && offsets == [range.end] {
            edits.push((range.clone(), format!("{prefix}{suffix}")));
        } else {
            edits.extend(offsets.iter().map(|&at| (at..at, prefix.to_owned())));
            if !suffix.is_empty() {
                edits.push((range.end..range.end, suffix.to_owned()));
            }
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
        true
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
            let draft = self.compose(cx).draft;
            let image = format!("[{}]", tr("composer.draft.image"));
            let html = draft.to_html().replace(teams_core::OBJECT_MARK, &image);
            let blocks = strip_image_placeholders(layout_blocks(&html_to_spans(&html)));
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
                .child(render_blocks(
                    &blocks,
                    "composer-markdown-preview",
                    false,
                    cx,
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
