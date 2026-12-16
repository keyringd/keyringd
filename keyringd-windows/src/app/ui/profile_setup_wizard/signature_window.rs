use crate::app::ui::AuxiliaryWindow;
use keyringd_ui_core::profile_setup_window::{ProfileSetupEvent, SignatureSettings};
use keyringd_ui_core::runtime::UiEventTarget;
use keyringd_ui_core::text;
use windows_reactor::{
    BackgroundExt, Element, GridChildExt, GridLength, HorizontalAlignment, InputExt,
    KeyboardAccelerator, LayoutExt, PaddingExt, TextStyleExt, ThemeRef, Thickness, VirtualKey,
    VirtualKeyModifiers, border, button, grid, hstack, scroll_viewer, text_block, vstack,
};

use std::{cell::Cell, rc::Rc};
use windows_reactor::{HookRef, RenderCx};

// Each Reactor window has its own render tree. Only the parent supplies the draft.
type Sheet = HookRef<Option<UiEventTarget<Option<SignatureSettings>>>>;

pub(super) fn render(
    cx: &mut RenderCx,
    owner: Rc<Cell<usize>>,
    draft: Option<SignatureSettings>,
    events: UiEventTarget<ProfileSetupEvent>,
) {
    let child: Sheet = cx.use_ref(None);
    cx.use_effect(draft, move || {
        if let Some(render) = child.get_cloned() {
            if draft.is_none() {
                child.borrow_mut().take();
            }
            render.send(draft);
        } else if let Some(options) = draft
            && let Err(error) = open(owner.get(), options, events.clone(), child)
        {
            tracing::error!(%error, "Failed to open signature settings");
            events.send(ProfileSetupEvent::SignatureSettingsCancelled);
        }
    });
}

fn open(
    owner: usize,
    options: SignatureSettings,
    target: UiEventTarget<ProfileSetupEvent>,
    child: Sheet,
) -> anyhow::Result<()> {
    let height = match options {
        SignatureSettings::Ca { .. } => 320.0,
        SignatureSettings::Device { .. } => 412.0,
    };
    AuxiliaryWindow::open_modal(
        text::PROFILE_SETUP_ADVANCED_TITLE,
        (546.0, height),
        owner,
        move |cx, window| {
            let (options, render_options) = cx.use_state(options);
            let child = child.clone();
            let close = window.clone();
            let cancelled = target.clone();
            cx.use_effect_with_cleanup((), move || {
                *child.borrow_mut() = Some(UiEventTarget::new(move |next| match next {
                    Some(options) => render_options.call(options),
                    None => close.close(),
                }));
                Some(move || {
                    // A native close (Escape or title bar) also discards the draft.
                    if child.borrow_mut().take().is_some() {
                        cancelled.send(ProfileSetupEvent::SignatureSettingsCancelled);
                    }
                })
            });
            let choices_target = target.clone();
            let choices = super::choice_group::choice_group(
                "signature-options",
                options.choices().iter().copied(),
                Some(options.selected()),
                move |index| choices_target.send(ProfileSetupEvent::SignatureChoiceChanged(index)),
            );
            let description: Element = if options.description().is_empty() {
                Element::Empty
            } else {
                text_block(options.description())
                    .foreground(ThemeRef::SecondaryText)
                    .wrap()
                    .into()
            };
            let body = vstack((
                text_block(options.title())
                    .font_size(20.0)
                    .semibold()
                    .wrap(),
                description,
                choices,
            ))
            .spacing(12.0);
            let body = scroll_viewer(border(body).padding(Thickness::uniform(24.0)));

            let ok = target.clone();
            let apply = move || ok.send(ProfileSetupEvent::SignatureSettingsApplied);
            let cancel = target.clone();
            let actions = border(
                hstack((
                    button("OK")
                        .accent()
                        .min_width(90.0)
                        .on_click(apply.clone()),
                    button(text::CANCEL).min_width(90.0).on_click(move || {
                        cancel.send(ProfileSetupEvent::SignatureSettingsCancelled)
                    }),
                ))
                .spacing(8.0)
                .horizontal_alignment(HorizontalAlignment::Right),
            )
            .padding(Thickness::xy(24.0, 16.0))
            .background(ThemeRef::LayerFill)
            .border_brush(ThemeRef::CardStroke)
            .border_thickness(Thickness {
                left: 0.0,
                top: 1.0,
                right: 0.0,
                bottom: 0.0,
            })
            .grid_row(1);
            let content = grid((body, actions))
                .rows([GridLength::STAR, GridLength::Auto])
                .keyboard_accelerator(KeyboardAccelerator::new(
                    VirtualKey::Enter,
                    VirtualKeyModifiers::None,
                    apply,
                ));
            window.content(content.into(), true)
        },
    )
}
