use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Bounds, MouseButton, Pixels, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext,
    point, px, size,
};

use crate::app_state::Selection;
use crate::layout_guard::frames::{collect, menu_item, menu_rows, mount};
use crate::views::message_actions::MESSAGE_TOOLBAR_TAG;
use crate::views::message_context_menu::{CONTEXT_MENU_TAG, REACTIONS_TAG};
use crate::views::message_row::{BUBBLE_META_TAGS, BUBBLE_TAGS, inline_selector};
use crate::views::reaction_picker::PICKER_QUICK_TAG;

const CHAT: &str = "demo-chat-priya";

fn inline_button(
    visual: &mut VisualTestContext,
    index: usize,
    name: &str,
) -> Option<Bounds<Pixels>> {
    visual.debug_bounds(Box::leak(inline_selector(index, name).into_boxed_str()))
}

#[gpui_kit::test]
fn primary_actions_stay_in_the_message_and_more_only_lists_other_commands(cx: &mut TestAppContext) {
    let _english = crate::i18n::locale_test_lock();
    let (handle, app) = mount(cx);
    let mut visual = VisualTestContext::from_window(handle, cx);
    visual.simulate_resize(size(px(1280.), px(800.)));
    visual.update(|_, cx| {
        app.update(cx, |state, cx| {
            state.set_default_reactions(vec!["heart".into(), "like".into()], cx);
            state.select(Selection::Chat(CHAT.into()), cx)
        })
    });
    collect(&mut visual, None);
    let mut bubbles: Vec<_> = BUBBLE_TAGS
        .iter()
        .enumerate()
        .filter_map(|(index, tag)| Some((index, visual.debug_bounds(tag)?)))
        .collect();
    bubbles.sort_by_key(|(_, bubble)| bubble.top());
    let [(own_index, own), (other_index, other)] = bubbles[..] else {
        panic!("expected both demo messages");
    };
    for (index, bubble) in [(own_index, own), (other_index, other)] {
        let more = inline_button(&mut visual, index, "more").expect("visible before hover");
        let react = inline_button(&mut visual, index, "react").unwrap();
        let reply = inline_button(&mut visual, index, "reply").unwrap();
        let edit = inline_button(&mut visual, index, "edit");
        assert_eq!(edit.is_some(), index == own_index);
        let time = visual.debug_bounds(BUBBLE_META_TAGS[index]).unwrap();
        let mut edge = bubble.left();
        for button in [Some(react), Some(reply), edit, Some(more)]
            .into_iter()
            .flatten()
        {
            assert!(button.size.width >= px(24.));
            assert!(
                bubble.contains(&button.origin) && bubble.contains(&button.bottom_right()),
                "button {button:?} leaves {bubble:?}"
            );
            assert!(button.left() >= edge);
            edge = button.right();
        }
        assert!(edge <= time.left());
        let start = point(bubble.left() + px(16.), bubble.top() + px(16.));
        visual.simulate_mouse_move(start, None, Default::default());
        collect(&mut visual, None);
        assert!(visual.debug_bounds(MESSAGE_TOOLBAR_TAG).is_none());
        assert!(visual.debug_bounds(CONTEXT_MENU_TAG).is_none());
        assert_eq!(visual.debug_bounds(BUBBLE_TAGS[index]), Some(bubble));
        assert_eq!(inline_button(&mut visual, index, "more"), Some(more));
        visual.simulate_click(more.center(), Default::default());
        collect(&mut visual, Some(CONTEXT_MENU_TAG));
        assert!(visual.debug_bounds(REACTIONS_TAG).is_none());
        assert!(menu_item(&mut visual, "Reply").is_none());
        assert!(menu_item(&mut visual, "Edit").is_none());
        assert!(menu_item(&mut visual, "Copy text").is_some());
        visual.simulate_click(more.center(), Default::default());
        collect(&mut visual, None);
        assert!(visual.debug_bounds(CONTEXT_MENU_TAG).is_none());
        visual.simulate_mouse_down(start, MouseButton::Right, Default::default());
        visual.simulate_mouse_up(start, MouseButton::Right, Default::default());
        collect(&mut visual, Some(CONTEXT_MENU_TAG));
        let popup = visual.debug_bounds(CONTEXT_MENU_TAG).unwrap();
        let reactions = visual.debug_bounds(REACTIONS_TAG).unwrap();
        assert!(popup.contains(&reactions.origin) && popup.contains(&reactions.bottom_right()));
        assert!(reactions.bottom() < popup.center().y);
        assert!(!popup.contains(&start));
        assert!(popup.top() >= px(0.) && popup.bottom() <= px(800.));
        assert!(visual.debug_bounds(MESSAGE_TOOLBAR_TAG).is_none());
        if index == own_index {
            visual.simulate_keystrokes("down");
            assert_eq!(
                menu_item(&mut visual, "Reply").unwrap().selected(),
                Some(true)
            );
            visual.simulate_keystrokes("escape");
        } else {
            // First of the two configured reactions, followed by the picker.
            visual.simulate_click(
                point(
                    reactions.left() + reactions.size.width / 6.,
                    reactions.center().y,
                ),
                Default::default(),
            );
        }
        collect(&mut visual, None);
        assert!(visual.debug_bounds(CONTEXT_MENU_TAG).is_none());
    }
    visual.update(|_, cx| {
        let state = app.read(cx);
        let reactions = |id| teams_core::reactions(&state.message_record(CHAT, id).unwrap());
        assert!(reactions("p1").is_empty());
        let received = reactions("p2");
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].reaction_type, "heart");
    });

    // The picker remains reachable after reacting, and choosing the same
    // reaction from the inline button toggles it off on the same message.
    let react = inline_button(&mut visual, other_index, "react").unwrap();
    visual.simulate_click(react.center(), Default::default());
    collect(&mut visual, Some(PICKER_QUICK_TAG));
    let quick = visual.debug_bounds(PICKER_QUICK_TAG).unwrap();
    assert!(quick.right() < react.left());
    visual.simulate_click(
        point(quick.left() + px(16.), quick.center().y),
        Default::default(),
    );
    collect(&mut visual, None);
    assert!(visual.debug_bounds(PICKER_QUICK_TAG).is_none());
    visual.update(|_, cx| {
        let message = app.read(cx).message_record(CHAT, "p2").unwrap();
        assert!(teams_core::reactions(&message).is_empty());
    });
}

#[gpui_kit::test]
fn scheduled_messages_keep_their_actions_until_the_timeline_scrolls(cx: &mut TestAppContext) {
    let _english = crate::i18n::locale_test_lock();
    let (handle, app) = mount(cx);
    let mut visual = VisualTestContext::from_window(handle, cx);
    visual.simulate_resize(size(px(1280.), px(800.)));
    visual.update(|_, cx| {
        app.update(cx, |state, cx| {
            state.scheduled_upserted(
                teams_core::ScheduledDraft {
                    id: "scheduled-demo".into(),
                    client_message_id: "draft-demo".into(),
                    inner_thread_id: CHAT.into(),
                    send_at: chrono::Utc::now() + chrono::Duration::hours(2),
                    html: "<p>Later</p>".into(),
                    delivery_state: None,
                },
                cx,
            );
            state.select(Selection::Chat(CHAT.into()), cx);
        })
    });
    collect(&mut visual, None);
    let (index, last) = BUBBLE_TAGS
        .iter()
        .enumerate()
        .filter_map(|(index, tag)| Some((index, visual.debug_bounds(tag)?)))
        .max_by_key(|(_, bubble)| bubble.top())
        .unwrap();
    assert!(inline_button(&mut visual, index, "edit").is_some());
    assert!(inline_button(&mut visual, index, "react").is_none());
    assert!(inline_button(&mut visual, index, "reply").is_none());
    let more = inline_button(&mut visual, index, "more").unwrap();
    visual.simulate_click(more.center(), Default::default());
    collect(&mut visual, Some(CONTEXT_MENU_TAG));
    assert!(menu_item(&mut visual, "Edit").is_none());
    assert!(menu_item(&mut visual, "Send now").is_some());
    assert!(menu_item(&mut visual, "Delete").is_some());
    visual.simulate_keystrokes("escape");
    collect(&mut visual, None);
    visual.simulate_mouse_down(last.center(), MouseButton::Right, Default::default());
    visual.simulate_mouse_up(last.center(), MouseButton::Right, Default::default());
    collect(&mut visual, Some(CONTEXT_MENU_TAG));
    assert!(visual.debug_bounds(REACTIONS_TAG).is_none());
    visual.update(|window, _| {
        let menu = window.within("popup-menu");
        assert_eq!(menu.find(0).label(), Some("Edit"));
        assert_eq!(menu.find(1).label(), Some("Send now"));
        assert_eq!(menu.find(3).label(), Some("Delete"));
    });
    visual.simulate_event(ScrollWheelEvent {
        position: last.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(80.))),
        ..Default::default()
    });
    collect(&mut visual, None);
    assert!(visual.debug_bounds(CONTEXT_MENU_TAG).is_none());
}

#[gpui_kit::test]
fn right_click_copies_the_selected_message_text(cx: &mut TestAppContext) {
    let _english = crate::i18n::locale_test_lock();
    let (handle, app) = mount(cx);
    let mut visual = VisualTestContext::from_window(handle, cx);
    visual.simulate_resize(size(px(1280.), px(800.)));
    visual.update(|_, cx| {
        app.update(cx, |state, cx| {
            state.select(Selection::Chat(CHAT.to_owned()), cx);
        })
    });
    collect(&mut visual, None);
    let bubbles: Vec<_> = BUBBLE_TAGS
        .iter()
        .filter_map(|tag| visual.debug_bounds(tag))
        .filter(|bubble| bubble.size.width > px(80.))
        .collect();
    let drag = |visual: &mut VisualTestContext, bubble: &Bounds<Pixels>| {
        let y = bubble.top() + px(18.);
        let start = point(bubble.left() + px(14.), y);
        let end = point(bubble.left() + px(44.), y);
        visual.simulate_mouse_down(start, MouseButton::Left, Default::default());
        visual.simulate_mouse_move(end, MouseButton::Left, Default::default());
        visual.simulate_mouse_up(end, MouseButton::Left, Default::default());
        collect(visual, None);
        visual.update(gpui_kit::base::TextSelection::selected_text)
    };
    let (index, selected) = bubbles
        .iter()
        .enumerate()
        .find_map(|(index, bubble)| {
            let selected = drag(&mut visual, bubble);
            (!selected.is_empty()).then_some((index, selected))
        })
        .expect("a demo message has a partial selection");
    assert_eq!(selected, "Have");
    let copy = |visual: &mut VisualTestContext, position| {
        visual.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
        visual.simulate_mouse_down(position, MouseButton::Right, Default::default());
        visual.simulate_mouse_up(position, MouseButton::Right, Default::default());
        collect(visual, Some(CONTEXT_MENU_TAG));
        let rows = menu_rows(visual);
        visual.update(|window, cx| {
            window.render_frame(cx);
            let mut menu = window.within("popup-menu");
            let index = rows
                .iter()
                .map(|row| row.index)
                .find(|&index| menu.find(index).label() == Some("Copy text"))
                .expect("message menu has the expected copy action");
            menu.click(index, cx);
        });
        visual
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap()
    };
    let other = bubbles
        .iter()
        .enumerate()
        .find(|(other_index, _)| *other_index != index)
        .expect("another demo message")
        .1;
    let other = point(other.left() + px(14.), other.top() + px(18.));
    let other_text = copy(&mut visual, other);
    assert!(!other_text.is_empty());
    assert_ne!(other_text, selected);
    collect(&mut visual, None);
    visual.update(gpui_kit::base::TextSelection::clear);
    assert_eq!(copy(&mut visual, other), other_text);
    collect(&mut visual, None);
    let bubble = &bubbles[index];
    assert_eq!(drag(&mut visual, bubble), selected);
    let position = point(bubble.left() + px(26.), bubble.top() + px(18.));
    assert_eq!(copy(&mut visual, position), selected);
}
