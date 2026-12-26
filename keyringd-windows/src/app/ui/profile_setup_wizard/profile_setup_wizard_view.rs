use super::action_button::action_button;
use crate::app::ui::pin_prompt_window::PinPromptView;
use crate::app::ui::profile_setup_interaction::ProfileSetupInteractionPage;
use crate::app::ui::profile_setup_wizard::{CompletionPage, ProfileFormPage};
use keyringd_ui_core::pin_prompt_window::{PinPromptEvent, PinPromptState, SecurityKeyPinPrompt};
use keyringd_ui_core::profile_setup_window::ProfileSetupEvent;
use keyringd_ui_core::profile_setup_window::ProfileSetupWindowState;

use keyringd_ui_core::runtime::UiEventTarget;
use keyringd_ui_core::text as ui_text;
use windows_reactor::{
    AccessibilityExt, BackgroundExt, DispatcherTimer, Element, ElementRef, GridChildExt,
    GridLength, HorizontalAlignment, InputExt, KeyExt, KeyboardAccelerator, LayoutExt, PaddingExt,
    RenderCx, TextBoxHandle, ThemeRef, Thickness, VirtualKey, VirtualKeyModifiers, border,
    component, grid, hstack, scroll_viewer, text_block, vstack,
};

pub(crate) struct ProfileSetupWizardView;
impl ProfileSetupWizardView {
    pub(crate) fn render(
        cx: &mut RenderCx,
        state: &ProfileSetupWindowState,
        interaction: &keyringd_ui_core::profile_setup_window::ProfileSetupInteractionPresentation,
        events: UiEventTarget<ProfileSetupEvent>,
        owner: std::rc::Rc<std::cell::Cell<usize>>,
    ) -> Element {
        super::signature_window::render(
            cx,
            owner,
            state.signature_draft().cloned(),
            events.clone(),
        );
        let input = cx.use_element_ref::<TextBoxHandle>();
        Self::focus_name_input(
            cx,
            input.clone(),
            state.page() == keyringd_ui_core::profile_setup_window::WizardPage::Name,
        );
        if let Some(request_id) = interaction.pin_request_id() {
            let prompt = interaction
                .pin_prompt()
                .expect("PIN request has input fields");
            return component(
                move |(state, prompt): &(ProfileSetupWindowState, SecurityKeyPinPrompt),
                      cx: &mut RenderCx| {
                    Self::pin_page(cx, state, prompt, request_id, events.clone())
                },
                (state.clone(), prompt),
            )
            .with_key(format!("profile-pin-{request_id:?}"));
        }
        let primary_event = if state.roaming_key_selection().is_some() {
            ProfileSetupEvent::RoamingKeySelectionConfirmed
        } else if state.completed_id().is_some() {
            ProfileSetupEvent::Dismissed
        } else if matches!(
            state.editing_page(),
            Some(keyringd_ui_core::profile_setup_window::EditingPage::PasskeyNotFound(_))
        ) {
            ProfileSetupEvent::PasskeyNotFoundChoiceConfirmed
        } else {
            ProfileSetupEvent::SetupRequested
        };
        let enter_events = events.clone();
        let escape_events = events.clone();
        let (content, footer) = if let Some(id) = state.completed_id().cloned() {
            let trust_events = enter_events.clone();

            let done_events = enter_events.clone();

            Self::layout(
                ui_text::PROFILE_SETUP_COMPLETED_TITLE,
                CompletionPage::render(
                    keyringd_ui_core::profile_setup_window::completed_description(
                        state
                            .completed_profile()
                            .expect("completed setup has a profile")
                            .display_name(),
                    ),
                    state.notice_message().map(str::to_owned),
                ),
                hstack((
                    action_button(ui_text::TRUST_ENTRIES_MENU_ACTION)
                        .automation_id("profile-setup-public-keys")
                        .with_key("setup-trust")
                        .on_click(move || {
                            trust_events.send(ProfileSetupEvent::ShowTrustEntries);
                        }),
                    action_button(ui_text::DONE)
                        .automation_id("profile-setup-done")
                        .with_key(format!("setup-done-{}", id.as_str()))
                        .accent()
                        .on_click(move || {
                            done_events.send(ProfileSetupEvent::Dismissed);
                        }),
                ))
                .spacing(8.0)
                .horizontal_alignment(HorizontalAlignment::Right)
                .into(),
            )
        } else if let Some(selection) = state.roaming_key_selection() {
            let continue_events = enter_events.clone();

            let cancel_events = enter_events.clone();

            Self::layout(
                state.selection_heading(),
                crate::app::ui::profile_setup_wizard::RoamingKeySelectionPage::render(
                    selection,
                    state.selection_description(),
                    events.clone(),
                ),
                hstack((
                    {
                        let back_events = events.clone();
                        action_button(ui_text::BACK)
                            .on_click(move || back_events.send(ProfileSetupEvent::BackRequested))
                    },
                    action_button(keyringd_ui_core::text::CONTINUE)
                        .automation_id("profile-setup-select-passkey")
                        .accent()
                        .enabled(!selection.labels().is_empty())
                        .on_click(move || {
                            continue_events.send(ProfileSetupEvent::RoamingKeySelectionConfirmed)
                        }),
                    action_button(ui_text::CANCEL)
                        .automation_id("profile-setup-cancel")
                        .on_click(move || cancel_events.send(ProfileSetupEvent::Dismissed)),
                ))
                .spacing(8.0)
                .horizontal_alignment(HorizontalAlignment::Right)
                .into(),
            )
        } else if let Some(keyringd_ui_core::profile_setup_window::EditingPage::PasskeyNotFound(
            choice,
        )) = state.editing_page()
        {
            use keyringd_ui_core::profile_setup_window::PasskeyNotFoundChoice;
            use windows_reactor::vstack;
            let choice_events = enter_events.clone();

            let next_events = enter_events.clone();

            let back_events = enter_events.clone();

            let cancel_events = enter_events.clone();

            Self::layout(
                ui_text::PROFILE_SETUP_NOT_FOUND_TITLE,
                vstack((
                    text_block(ui_text::PROFILE_SETUP_NOT_FOUND)
                        .automation_id("profile-setup-not-found")
                        .wrap(),
                    super::choice_group::choice_group(
                        "profile-setup-not-found-choice",
                        [
                            (
                                ui_text::PROFILE_SETUP_TRY_ANOTHER_DEVICE,
                                ui_text::PROFILE_SETUP_TRY_ANOTHER_DESCRIPTION,
                            ),
                            (
                                ui_text::PROFILE_SETUP_CREATE_INSTEAD,
                                ui_text::PROFILE_SETUP_CREATE_INSTEAD_DESCRIPTION,
                            ),
                        ],
                        Some(usize::from(
                            choice == PasskeyNotFoundChoice::CreateNewPasskey,
                        )),
                        move |index| {
                            choice_events.send(ProfileSetupEvent::PasskeyNotFoundChoiceChanged(
                                if index == 0 {
                                    PasskeyNotFoundChoice::TryAnotherDevice
                                } else {
                                    PasskeyNotFoundChoice::CreateNewPasskey
                                },
                            ))
                        },
                    ),
                ))
                .spacing(14.0)
                .into(),
                hstack((
                    action_button(ui_text::BACK)
                        .on_click(move || back_events.send(ProfileSetupEvent::BackToSetup)),
                    action_button(ui_text::CONTINUE)
                        .automation_id("profile-setup-not-found-continue")
                        .accent()
                        .on_click(move || {
                            next_events.send(ProfileSetupEvent::PasskeyNotFoundChoiceConfirmed)
                        }),
                    action_button(ui_text::CANCEL)
                        .automation_id("profile-setup-cancel")
                        .on_click(move || cancel_events.send(ProfileSetupEvent::Dismissed)),
                ))
                .spacing(8.0)
                .horizontal_alignment(HorizontalAlignment::Right)
                .into(),
            )
        } else if state.is_running() && !state.configuring_device() {
            let body = ProfileSetupInteractionPage::render(interaction, events.clone());
            let heading = if interaction.is_cancelling() {
                interaction.title()
            } else {
                interaction.stage_title()
            };
            Self::layout(
                &heading,
                body,
                Self::interaction_actions(state, events, Element::Empty),
            )
        } else {
            let on_event = events.clone();
            let create_events = enter_events.clone();

            let cancel_events = enter_events.clone();

            let back_events = events.clone();
            let back: Element = if state.can_go_back() {
                action_button(ui_text::BACK)
                    .automation_id("profile-setup-back")
                    .on_click(move || back_events.send(ProfileSetupEvent::BackRequested))
                    .into()
            } else {
                Element::Empty
            };
            let cancel: Element = if state.is_running() {
                action_button(ui_text::CANCEL)
                    .automation_id("profile-setup-cancel")
                    .on_click(move || cancel_events.send(ProfileSetupEvent::Dismissed))
                    .into()
            } else {
                Element::Empty
            };
            let body = ProfileFormPage::render(state, input, on_event);
            let format: Element = if state.can_edit_signature() {
                action_button(ui_text::PROFILE_SETUP_ADVANCED)
                    .automation_id("profile-setup-advanced-settings")
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .on_click(move || events.send(ProfileSetupEvent::SignatureSettingsRequested))
                    .into()
            } else {
                Element::Empty
            };
            let navigation = hstack((
                back,
                cancel,
                action_button(state.submit_label())
                    .automation_id("profile-setup-create")
                    .with_key(format!("submit-{:?}", state.page()))
                    .accent()
                    .enabled(state.can_start())
                    .on_click(move || {
                        create_events.send(ProfileSetupEvent::SetupRequested);
                    }),
            ))
            .spacing(8.0)
            .horizontal_alignment(HorizontalAlignment::Right);
            let (content, footer) = Self::layout(state.heading(), body, navigation.into());
            if state.can_edit_signature() {
                let main = grid((
                    border(content),
                    border(format)
                        .padding(Thickness::xy(24.0, 16.0))
                        .grid_row(1),
                ))
                .rows([GridLength::STAR, GridLength::Auto]);
                (main.into(), footer)
            } else {
                (content, footer)
            }
        };

        Self::frame(
            state,
            content,
            footer,
            move || enter_events.send(primary_event.clone()),
            escape_events,
        )
    }

    fn pin_page(
        cx: &mut RenderCx,
        state: &ProfileSetupWindowState,
        prompt: &SecurityKeyPinPrompt,
        request_id: keyringd_ui_core::key_operation::KeyInteractionId,
        events: UiEventTarget<ProfileSetupEvent>,
    ) -> Element {
        let completion = events
            .clone()
            .map(move |command| ProfileSetupEvent::PinCompleted {
                request_id,
                command,
            });
        let (pin, update) = cx.use_reducer(PinPromptState::for_prompt(prompt));
        let fields = PinPromptView::fields(prompt, &pin, &update, &completion);
        let submit =
            move || PinPromptView::dispatch(&update, &completion, PinPromptEvent::SubmitRequested);
        let click = submit.clone();
        let primary = action_button(prompt.submit_label())
            .automation_id("profile-setup-pin-submit")
            .accent()
            .enabled(pin.can_submit())
            .on_click(click);
        let actions = Self::interaction_actions(state, events.clone(), primary.into());
        let (content, footer) = Self::layout(
            prompt.heading(),
            vstack(fields).spacing(16.0).into(),
            actions,
        );
        Self::frame(state, content, footer, submit, events)
    }

    fn interaction_actions(
        state: &ProfileSetupWindowState,
        events: UiEventTarget<ProfileSetupEvent>,
        primary: Element,
    ) -> Element {
        let back_events = events.clone();
        let back: Element = if state.can_go_back() {
            action_button(ui_text::BACK)
                .automation_id("profile-setup-back")
                .on_click(move || back_events.send(ProfileSetupEvent::BackRequested))
                .into()
        } else {
            Element::Empty
        };
        hstack((
            back,
            action_button(ui_text::CANCEL)
                .automation_id("profile-setup-cancel")
                .with_key("setup-cancel")
                .on_click(move || events.send(ProfileSetupEvent::Dismissed)),
            primary,
        ))
        .spacing(8.0)
        .horizontal_alignment(HorizontalAlignment::Right)
        .into()
    }

    fn frame(
        state: &ProfileSetupWindowState,
        content: Element,
        footer: Element,
        enter: impl Fn() + 'static,
        escape_events: UiEventTarget<ProfileSetupEvent>,
    ) -> Element {
        let rail = super::setup_progress::render(state);
        grid((
            grid((rail, border(content).grid_column(1)))
                .columns([GridLength::Auto, GridLength::STAR]),
            border(footer)
                .padding(Thickness::uniform(16.0))
                .background(ThemeRef::LayerFill)
                .border_brush(ThemeRef::CardStroke)
                .border_thickness(Thickness {
                    left: 0.0,
                    top: 1.0,
                    right: 0.0,
                    bottom: 0.0,
                })
                .grid_row(1),
        ))
        .rows([GridLength::STAR, GridLength::Auto])
        .keyboard_accelerator(KeyboardAccelerator::new(
            VirtualKey::Enter,
            VirtualKeyModifiers::None,
            enter,
        ))
        .keyboard_accelerator(KeyboardAccelerator::new(
            VirtualKey::Escape,
            VirtualKeyModifiers::None,
            move || {
                escape_events.send(ProfileSetupEvent::Dismissed);
            },
        ))
        .into()
    }

    fn focus_name_input(cx: &mut RenderCx, input: ElementRef<TextBoxHandle>, editing: bool) {
        cx.use_effect_with_cleanup(editing, move || {
            let timer = editing
                .then(|| {
                    DispatcherTimer::new_one_shot(std::time::Duration::from_millis(1), move || {
                        let _ = input.focus();
                    })
                    .ok()
                })
                .flatten();
            Some(move || drop(timer))
        });
    }

    fn layout(heading: &str, content: Element, footer: Element) -> (Element, Element) {
        let page = grid((
            border(
                text_block(heading)
                    .automation_id("profile-setup-title")
                    .font_size(24.0)
                    .semibold()
                    .wrap(),
            )
            .padding(Thickness {
                left: 24.0,
                top: 24.0,
                right: 24.0,
                bottom: 0.0,
            })
            .grid_row(0),
            scroll_viewer(border(content).padding(Thickness::xy(24.0, 12.0))).grid_row(1),
        ))
        .rows([GridLength::Auto, GridLength::STAR]);
        (page.into(), footer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyringd_fido_client::{InteractionId, OperationId};
    use keyringd_ui_core::ComponentModel;
    use std::rc::Rc;

    fn buttons<'a>(element: &'a Element, labels: &mut Vec<&'a str>) {
        match element {
            Element::Button(button) => {
                assert_eq!(button.modifiers.min_width, Some(96.0));
                assert!(button.modifiers.width.is_none());
                labels.push(&button.content);
            }
            Element::Border(border) => buttons(&border.child, labels),
            Element::ScrollViewer(viewer) => buttons(&viewer.child, labels),
            Element::StackPanel(panel) => {
                for child in &panel.children {
                    buttons(child, labels);
                }
            }
            Element::Grid(grid) => {
                for child in &grid.children {
                    buttons(child, labels);
                }
            }
            _ => {}
        }
    }

    keyringd_testkit::scenario! {
        group "ProfileSetupWizardView::pin_page" {
            case "PIN actions belong to the wizard footer" {
                verify "render a single cancel and submit row outside the scrolling form" {
                    let mut state = ProfileSetupWindowState::default();
                    state.update(ProfileSetupEvent::NameChanged("Work".into()).into());
                    state.update(ProfileSetupEvent::SetupRequested.into());
                    assert!(state.can_go_back());
                    for prompt in [
                        SecurityKeyPinPrompt::NewPiv,
                        SecurityKeyPinPrompt::Piv { warn_about_factory_defaults: false },
                        SecurityKeyPinPrompt::Existing { attempts_left: None, reason: String::new() },
                    ] {
                        let mut cx = RenderCx::new(Rc::new(|| {}));
                        let page = ProfileSetupWizardView::pin_page(
                            &mut cx, &state, &prompt, InteractionId::new(OperationId::new(1), 1).into(),
                            UiEventTarget::new(|_| {}),
                        );
                        let Element::Grid(frame) = page else { panic!("missing wizard frame") };
                        let mut labels = Vec::new();
                        buttons(&frame.children[0], &mut labels);
                        assert!(labels.is_empty());
                        buttons(&frame.children[1], &mut labels);
                        assert_eq!(labels, [ui_text::BACK, ui_text::CANCEL, prompt.submit_label()]);
                    }
                }
            }
        }
    }
}
