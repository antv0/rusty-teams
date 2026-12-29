use std::cell::OnceCell;
use std::rc::Rc;

use app_ui_kit::layout::ISLAND_GAP;
use gpui_kit::base::{GlobalState, POPUP_PRIORITY};
use gpui_kit::component::fluent::{
    MENU_ICON_GAP, MENU_ICON_SLOT, MENU_ITEM_PADDING_X, MENU_LABEL_INSET, MENU_LIST_PADDING,
};
use gpui_kit::component::h_flex;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::message_actions::{
    BAR_BUTTON, MenuActions, MessageMenu, message_toolbar, picker_button, reaction_button,
};
use super::scheduled_toolbar::{ScheduledMenu, scheduled_toolbar};
use super::toolbar_placement::TOOLBAR_HEIGHT;

pub const CONTEXT_MENU_TAG: &str = "message-context-menu";
pub const REACTIONS_TAG: &str = "message-context-menu/reactions";
const MENU_ROOM: f32 = 240.;

type Close = Rc<dyn Fn(bool, &mut App)>;

#[derive(Clone, Copy)]
pub(super) enum MenuAnchor {
    More(Bounds<Pixels>),
    RightClick(Point<Pixels>),
}

pub(super) enum RowMenu {
    Message(Box<MessageMenu>),
    Scheduled(ScheduledMenu),
}

impl RowMenu {
    pub(super) fn toolbar(self, cx: &App) -> AnyElement {
        match self {
            Self::Message(menu) => message_toolbar(*menu, cx),
            Self::Scheduled(menu) => scheduled_toolbar(menu),
        }
    }

    fn fill(
        self,
        popup: PopupMenu,
        open: &OpenContextMenu,
        close: Close,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let full = matches!(open.anchor, MenuAnchor::RightClick(_));
        let mut menu = match self {
            Self::Scheduled(menu) => return menu.fill(popup, full),
            Self::Message(menu) => menu,
        };
        if !full {
            // These commands already have their own buttons inside the message.
            menu.reply = None;
            menu.edit = None;
            return MenuActions::of(&menu).fill(popup, true, window, cx);
        }
        let actions = MenuActions::for_context_menu(&menu, open.selection.as_deref());
        menu.done = Rc::new(move |_, cx| close(false, cx));
        let padding = MENU_LIST_PADDING + MENU_ITEM_PADDING_X + MENU_LABEL_INSET;
        let width = px(BAR_BUTTON * (menu.quick.len() + 1) as f32) + padding * 2.;
        let reactions = PopupMenuItem::element(move |_, cx| {
            // Use the full row, including the icon column reserved for the commands below.
            h_flex()
                .debug_selector(|| REACTIONS_TAG.into())
                .ml(-(MENU_ICON_SLOT + MENU_ICON_GAP))
                .min_h(px(TOOLBAR_HEIGHT))
                .flex_wrap()
                .items_center()
                .justify_around()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    GlobalState::suppress_text_selection(cx)
                })
                .children(
                    menu.quick
                        .iter()
                        .enumerate()
                        .map(|(index, glyph)| reaction_button(&menu, glyph, index)),
                )
                .child(picker_button(&menu, cx))
        })
        // Only the buttons are interactive. Arrow keys should start on Reply.
        .disabled(true);
        let available = window.viewport_size().width - px(2. * ISLAND_GAP);
        let popup = popup
            .min_w(width.min(available))
            .item(reactions)
            .separator();
        actions.fill(popup, true, window, cx)
    }
}

/// Keep one popup, including its keyboard selection and submenus, across timeline redraws.
#[derive(Clone)]
pub struct OpenContextMenu {
    pub key: String,
    anchor: MenuAnchor,
    selection: Option<String>,
    popup: Rc<OnceCell<(Entity<PopupMenu>, Subscription)>>,
}

impl OpenContextMenu {
    pub(super) fn new(key: &str, anchor: MenuAnchor, selection: Option<String>) -> Self {
        Self {
            key: key.to_owned(),
            anchor,
            selection,
            popup: Rc::default(),
        }
    }

    pub(super) fn render(
        &self,
        menu: RowMenu,
        prefer_left: bool,
        close: Close,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (popup, _) = self.popup.get_or_init(|| {
            let popup = PopupMenu::build(window, cx, |popup, window, cx| {
                let popup = popup
                    .when_some(window.focused(cx), |popup, focus| {
                        popup.action_context(focus)
                    })
                    .max_h(window.viewport_size().height - px(2. * ISLAND_GAP))
                    .scrollable(true);
                menu.fill(popup, self, close.clone(), window, cx)
            });
            popup.focus_handle(cx).focus(window, cx);
            let subscription = cx.subscribe(&popup, move |_, _: &DismissEvent, cx| close(true, cx));
            (popup, subscription)
        });
        // Grow away from the message unless that would pin the menu over the trigger.
        let anchor = match self.anchor {
            MenuAnchor::More(bounds) => bounds,
            MenuAnchor::RightClick(position) => Bounds::new(position, Size::default()),
        };
        let left = anchor.left();
        let right = window.viewport_size().width - anchor.right();
        let open_left = if left.min(right) < px(MENU_ROOM) {
            left > right
        } else {
            prefer_left
        };
        let (corner, x) = if open_left {
            (Anchor::TopRight, anchor.left() - px(ISLAND_GAP))
        } else {
            (Anchor::TopLeft, anchor.right() + px(ISLAND_GAP))
        };
        deferred(
            anchored()
                .position(point(x, anchor.top()))
                .anchor(corner)
                .snap_to_window_with_margin(Edges::all(px(ISLAND_GAP)))
                .child(
                    div()
                        .id(ElementId::Name(
                            format!("{CONTEXT_MENU_TAG}-{}", self.key).into(),
                        ))
                        .debug_selector(|| CONTEXT_MENU_TAG.into())
                        .occlude()
                        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                        .child(popup.clone()),
                ),
        )
        .with_priority(POPUP_PRIORITY)
        .into_any_element()
    }
}
