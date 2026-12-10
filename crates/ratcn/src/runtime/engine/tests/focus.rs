//! Where focus resolves to, how Tab and focus keys move it, and what happens
//! to a path whose target is not in the tree.

use super::*;
use crate::{ButtonSize, ButtonWidget};
use ratatui::widgets::Widget;

#[test]
fn no_focus_paints_neither_button_ring_while_default_and_empty_intent_still_choose_first() {
    for (focus, auto) in [
        (FocusState::none(), false),
        (FocusState::default(), true),
        (FocusState::intent([] as [&str; 0]), true),
    ] {
        let state = FocusTestState { focus };
        let mut driver = focus_driver(20, 3);
        driver.render(&state, |ctx| {
            for (id, x) in [("first", 0), ("last", 10)] {
                ctx.component(
                    id,
                    Button::new(id)
                        .outline()
                        .size(ButtonSize::Large)
                        .on_press(move || FocusTestMsg::Activated(vec![ChildId::Static(id)])),
                    Rect::new(x, 0, 10, 3),
                );
            }
        });

        let mut expected = Buffer::empty(driver.area());
        for (id, x) in [("first", 0), ("last", 10)] {
            ButtonWidget::new(id)
                .outline()
                .size(ButtonSize::Large)
                .themed(&Theme::default_dark())
                .focused(auto && x == 0)
                .render(Rect::new(x, 0, 10, 3), &mut expected);
        }
        assert_eq!(driver.buffer(), &expected);
        if !auto {
            assert!(driver.ratcn.resolved_focus.is_none());
            assert_eq!(
                driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
                EventResult::Ignored,
                "no base control receives keyboard activation while none is focused"
            );
        }
    }
}

#[test]
fn traversal_root_hotkeys_and_pointer_focus_can_enter_a_blurred_tree() {
    for (event, target) in [
        (Event::Key(KeyEvent::new(KeyCode::Tab)), "first"),
        (Event::Key(KeyEvent::new(KeyCode::BackTab)), "last"),
        (Event::Key(KeyEvent::new(KeyCode::Char('x'))), "last"),
        (mouse(MouseKind::Down(MouseButton::Left), 11, 0), "last"),
    ] {
        let mut state = FocusTestState {
            focus: FocusState::none(),
        };
        let mut driver = Driver::with(
            Ratcn::new()
                .focus(|state: &FocusTestState| &state.focus, FocusTestMsg::Focus)
                .focus_key('x', ["last"]),
            20,
            1,
        );
        driver.render(&state, |ctx| {
            ctx.component("first", FocusLeaf::enabled(), Rect::new(0, 0, 8, 1));
            ctx.component("last", FocusLeaf::enabled(), Rect::new(10, 0, 8, 1));
        });

        let expected = FocusState::intent([target]);
        assert_eq!(
            driver.ratcn.focus_path(&[ChildId::Static(target)]),
            Some(expected.clone()),
            "programmatic focus requests remain available while blurred"
        );
        let EventResult::Emit(FocusTestMsg::Focus(focus)) = driver.event(event, &state) else {
            panic!("input must be able to focus {target} from none");
        };
        assert_eq!(focus, expected);
        assert!(!focus.is_none());
        state.focus = focus;
        assert_eq!(
            driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
            EventResult::Emit(FocusTestMsg::Activated(vec![ChildId::Static(target)])),
            "the focus message must leave the tree ready for keyboard input"
        );
    }
}

struct FocusComposite {
    parent_rendered: FocusRenderLog,
    child_rendered: FocusRenderLog,
}

impl Component<FocusTestState, FocusTestMsg> for FocusComposite {
    fn declare(&mut self, ctx: &mut DeclareCtx<'_, FocusTestState, FocusTestMsg>) {
        let area = ctx.area();
        ctx.component(
            ChildId::Static("child"),
            FocusLeaf::recording(Rc::clone(&self.child_rendered)),
            area,
        );
    }

    fn paint(&mut self, ctx: &mut PaintCtx<'_, FocusTestState>) {
        self.parent_rendered
            .borrow_mut()
            .push((ctx.focused(), ctx.contains_focus()));
    }

    fn handle_event(
        &mut self,
        event: &Event,
        _state: &FocusTestState,
        ctx: &mut EventCtx<'_>,
    ) -> EventResult<FocusTestMsg> {
        match event {
            Event::Key(key) if key.code == KeyCode::Char('p') => {
                EventResult::Emit(FocusTestMsg::Parent(ctx.path().to_vec()))
            }
            _ => EventResult::Ignored,
        }
    }

    fn scope_options(&self, _state: &FocusTestState) -> ScopeOptions {
        ScopeOptions::default()
    }
}

struct EmptyComposite {
    rendered: FocusRenderLog,
    focusable: bool,
}

impl Component<FocusTestState, FocusTestMsg> for EmptyComposite {
    fn declare(&mut self, _ctx: &mut DeclareCtx<'_, FocusTestState, FocusTestMsg>) {}

    fn paint(&mut self, ctx: &mut PaintCtx<'_, FocusTestState>) {
        self.rendered
            .borrow_mut()
            .push((ctx.focused(), ctx.contains_focus()));
    }

    fn scope_options(&self, _state: &FocusTestState) -> ScopeOptions {
        ScopeOptions::default().focusable(self.focusable)
    }
}

fn render_timing_button(
    driver: &mut Driver<ButtonTimingState, ButtonTimingMsg>,
    state: &ButtonTimingState,
    message: impl Fn() -> ButtonTimingMsg + 'static,
) {
    let message = Rc::new(message);
    let area = driver.area();
    driver.render(state, |ctx| {
        let message = Rc::clone(&message);
        ctx.component(
            ChildId::Static("save"),
            Button::new("Save")
                .disabled(state.saving)
                .on_press(move || message()),
            area,
        );
    });
}

#[test]
fn startup_focus_renders_and_routes_to_the_first_focusable_leaf() {
    let state = FocusTestState::default();
    let rendered = Rc::new(RefCell::new(Vec::new()));
    let first_rendered = Rc::clone(&rendered);
    let second_rendered = Rc::clone(&rendered);
    let mut driver = wrapping_focus_driver(10, 3);

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("pane"),
            Rect::ZERO,
            ScopeOptions::default(),
            |ctx| {
                ctx.component(
                    ChildId::Static("first"),
                    FocusLeaf::recording(Rc::clone(&first_rendered)),
                    area,
                );
                ctx.component(
                    ChildId::Static("second"),
                    FocusLeaf::recording(Rc::clone(&second_rendered)),
                    area,
                );
            },
        );
    });

    // Paint reports the resolved focus, once per leaf: startup focus
    // landed on the first, and that is what painted focused.
    assert_eq!(*rendered.borrow(), vec![(true, true), (false, false)]);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(FocusTestMsg::Activated(vec![
            ChildId::Static("pane"),
            ChildId::Static("first"),
        ]))
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("pane"),
            ChildId::Static("second"),
        ])))
    );
}

#[test]
fn startup_focus_skips_collapsed_candidates_and_routing_agrees() {
    let state = FocusTestState::default();
    let collapsed = Rc::new(RefCell::new(Vec::new()));
    let visible = Rc::new(RefCell::new(Vec::new()));
    let mut driver = focus_driver(10, 2);

    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("group"),
            Rect::new(0, 0, 4, 1),
            ScopeOptions::default(),
            |ctx| {
                ctx.component(
                    ChildId::Static("collapsed"),
                    FocusLeaf::recording(Rc::clone(&collapsed)),
                    Rect::new(0, 0, 0, 1),
                );
            },
        );
        ctx.component(
            ChildId::Static("visible"),
            FocusLeaf::recording(Rc::clone(&visible)),
            Rect::new(5, 0, 4, 1),
        );
    });

    // Focus resolves between the passes against actual geometry, so the
    // zero-area candidate is never targeted: startup focus lands on the
    // visible leaf, paints there, and routes there — render and routing
    // agree because both come from the same resolution.
    assert_eq!(*collapsed.borrow(), [(false, false)]);
    assert_eq!(*visible.borrow(), [(true, true)]);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(FocusTestMsg::Activated(vec![ChildId::Static("visible")])),
        "routing targets the leaf that actually painted focused"
    );
}

#[test]
fn empty_focus_renders_and_routes_to_the_active_modal() {
    let state = FocusTestState::default();
    let base = Rc::new(RefCell::new(Vec::new()));
    let modal = Rc::new(RefCell::new(Vec::new()));
    let mut driver = focus_driver(10, 3);

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.component(
            ChildId::Static("base"),
            FocusLeaf::recording(Rc::clone(&base)),
            area,
        );
        ctx.modal(
            ChildId::Static("modal"),
            FocusLeaf::recording(Rc::clone(&modal)),
            area,
        );
    });

    // Startup focus resolves once, against the complete tree — the modal
    // is already known, so only the modal paints focused.
    assert_eq!(*base.borrow(), [(false, false)]);
    assert_eq!(*modal.borrow(), [(true, true)]);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(FocusTestMsg::Activated(vec![ChildId::Static("modal")]))
    );
}

#[test]
fn composite_reports_focus_within_and_receives_bubbled_events() {
    let state = FocusTestState::default();
    let parent_rendered = Rc::new(RefCell::new(Vec::new()));
    let child_rendered = Rc::new(RefCell::new(Vec::new()));
    let mut driver = wrapping_focus_driver(10, 3);

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.component(
            ChildId::Static("composite"),
            FocusComposite {
                parent_rendered: Rc::clone(&parent_rendered),
                child_rendered: Rc::clone(&child_rendered),
            },
            area,
        );
    });

    assert_eq!(*parent_rendered.borrow(), vec![(false, true)]);
    assert_eq!(*child_rendered.borrow(), vec![(true, true)]);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Char('p'))), &state),
        EventResult::Emit(FocusTestMsg::Parent(vec![ChildId::Static("composite")]))
    );
}

#[test]
fn empty_composite_does_not_claim_sibling_focus_but_can_focus_itself() {
    let state = FocusTestState::default();
    let empty_rendered = Rc::new(RefCell::new(Vec::new()));
    let leaf_rendered = Rc::new(RefCell::new(Vec::new()));
    let mut driver = Driver::<FocusTestState, FocusTestMsg>::new(10, 3);

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.component(
            ChildId::Static("empty"),
            EmptyComposite {
                rendered: Rc::clone(&empty_rendered),
                focusable: false,
            },
            area,
        );
        ctx.component(
            ChildId::Static("leaf"),
            FocusLeaf::recording(Rc::clone(&leaf_rendered)),
            area,
        );
    });

    assert_eq!(*empty_rendered.borrow(), vec![(false, false)]);
    assert_eq!(*leaf_rendered.borrow(), vec![(true, true)]);

    empty_rendered.borrow_mut().clear();
    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.component(
            ChildId::Static("empty"),
            EmptyComposite {
                rendered: Rc::clone(&empty_rendered),
                focusable: true,
            },
            area,
        );
    });
    assert_eq!(*empty_rendered.borrow(), vec![(true, true)]);
}

#[test]
fn tab_and_backtab_traverse_siblings_and_honor_nested_escape_and_wrap() {
    let mut state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("left"), ChildId::Static("a2")]),
    };
    let mut driver = wrapping_focus_driver(10, 3);

    let render =
        |driver: &mut Driver<FocusTestState, FocusTestMsg>, state: &FocusTestState, left_wrap| {
            let area = driver.area();
            driver.render(state, |ctx| {
                ctx.component(ChildId::Static("before"), FocusLeaf::enabled(), area);
                ctx.scope(
                    ChildId::Static("left"),
                    Rect::ZERO,
                    ScopeOptions::default().tab_wrap(left_wrap),
                    |ctx| {
                        ctx.component(ChildId::Static("a1"), FocusLeaf::enabled(), area);
                        ctx.component(ChildId::Static("a2"), FocusLeaf::enabled(), area);
                    },
                );
                ctx.scope(
                    ChildId::Static("right"),
                    Rect::ZERO,
                    ScopeOptions::default(),
                    |ctx| {
                        ctx.component(ChildId::Static("b1"), FocusLeaf::enabled(), area);
                    },
                );
            });
        };

    render(&mut driver, &state, TabWrap::Escape);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::BackTab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("left"),
            ChildId::Static("a1"),
        ])))
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("right"),
            ChildId::Static("b1"),
        ])))
    );
    state.focus = FocusState::intent([ChildId::Static("left"), ChildId::Static("a1")]);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::BackTab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([ChildId::Static(
            "before"
        ),])))
    );

    render(&mut driver, &state, TabWrap::Wrap);
    state.focus = FocusState::intent([ChildId::Static("left"), ChildId::Static("a2")]);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("left"),
            ChildId::Static("a1"),
        ])))
    );
    state.focus = FocusState::intent([ChildId::Static("left"), ChildId::Static("a1")]);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::BackTab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("left"),
            ChildId::Static("a2"),
        ])))
    );
}

#[test]
fn both_shift_tab_representations_traverse_backward_but_ctrl_and_alt_do_not() {
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("second")]),
    };
    let mut driver = focus_driver(10, 2);
    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.component("first", FocusLeaf::enabled(), area);
        ctx.component("second", FocusLeaf::enabled(), area);
    });

    let key = |code, modifiers| Event::Key(KeyEvent { code, modifiers });
    for code in [KeyCode::Tab, KeyCode::BackTab] {
        assert_eq!(
            driver.event(
                key(
                    code,
                    Modifiers {
                        shift: true,
                        ..Modifiers::NONE
                    },
                ),
                &state,
            ),
            EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([ChildId::Static(
                "first"
            ),])))
        );
    }
    for code in [KeyCode::Tab, KeyCode::BackTab] {
        for modifiers in [
            Modifiers {
                ctrl: true,
                shift: true,
                ..Modifiers::NONE
            },
            Modifiers {
                alt: true,
                shift: true,
                ..Modifiers::NONE
            },
        ] {
            assert_eq!(
                driver.event(key(code, modifiers), &state),
                EventResult::Ignored
            );
        }
    }
}

#[test]
fn arrows_and_vi_keys_do_not_traverse_independent_components() {
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("first")]),
    };
    let mut driver = focus_driver(10, 2);
    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.component("first", FocusLeaf::enabled(), area);
        ctx.component("second", FocusLeaf::enabled(), area);
    });

    for code in [
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::Char('h'),
        KeyCode::Char('j'),
        KeyCode::Char('k'),
        KeyCode::Char('l'),
    ] {
        assert_eq!(
            driver.event(Event::Key(KeyEvent::new(code)), &state),
            EventResult::Ignored,
            "{code:?} belongs to the focused control, not focus traversal"
        );
    }
}

#[test]
fn reordering_preserves_identity_and_changes_tab_order() {
    let b = ChildId::Dynamic(Arc::from("b"));
    let mut state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("items"), b.clone()]),
    };
    let mut driver = wrapping_focus_driver(10, 3);

    let render = |driver: &mut Driver<FocusTestState, FocusTestMsg>,
                  state: &FocusTestState,
                  ids: [ChildId; 3]| {
        let area = driver.area();
        driver.render(state, |ctx| {
            ctx.scope(
                ChildId::Static("items"),
                Rect::ZERO,
                ScopeOptions::default(),
                |ctx| {
                    for id in &ids {
                        ctx.component(id.clone(), FocusLeaf::enabled(), area);
                    }
                },
            );
        });
    };

    render(
        &mut driver,
        &state,
        [
            ChildId::Dynamic(Arc::from("a")),
            b.clone(),
            ChildId::Dynamic(Arc::from("c")),
        ],
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("items"),
            ChildId::Dynamic(Arc::from("c")),
        ])))
    );

    render(
        &mut driver,
        &state,
        [
            ChildId::Dynamic(Arc::from("c")),
            b.clone(),
            ChildId::Dynamic(Arc::from("a")),
        ],
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(FocusTestMsg::Activated(vec![ChildId::Static("items"), b,]))
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("items"),
            ChildId::Dynamic(Arc::from("a")),
        ])))
    );
    state.focus = FocusState::default();
}

#[test]
fn absent_and_partial_focus_park_then_recover_at_scope_edges() {
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("items"), ChildId::Static("missing")]),
    };
    let mut driver = wrapping_focus_driver(10, 3);

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("items"),
            Rect::ZERO,
            ScopeOptions::default(),
            |ctx| {
                ctx.component(ChildId::Static("first"), FocusLeaf::enabled(), area);
                ctx.component(ChildId::Static("last"), FocusLeaf::enabled(), area);
            },
        );
    });

    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Ignored
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("items"),
            ChildId::Static("first"),
        ])))
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::BackTab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("items"),
            ChildId::Static("last"),
        ])))
    );
}

#[test]
fn parked_future_tree_intent_resolves_when_target_reappears() {
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("items"), ChildId::Static("target")]),
    };
    let mut driver = focus_driver(10, 3);

    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("items"),
            Rect::ZERO,
            ScopeOptions::default(),
            |_| {},
        );
    });
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Ignored
    );

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("items"),
            Rect::ZERO,
            ScopeOptions::default(),
            |ctx| {
                ctx.component(ChildId::Static("target"), FocusLeaf::enabled(), area);
            },
        );
    });
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(FocusTestMsg::Activated(vec![
            ChildId::Static("items"),
            ChildId::Static("target"),
        ]))
    );
}

#[test]
fn absent_focus_escapes_an_empty_scope_but_wrap_traps_it() {
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("left"), ChildId::Static("removed")]),
    };
    let mut driver = wrapping_focus_driver(10, 3);

    let render = |driver: &mut Driver<FocusTestState, FocusTestMsg>, left_wrap| {
        let area = driver.area();
        driver.render(&state, |ctx| {
            ctx.scope(
                ChildId::Static("left"),
                Rect::ZERO,
                ScopeOptions::default().tab_wrap(left_wrap),
                |_| {},
            );
            ctx.scope(
                ChildId::Static("right"),
                Rect::ZERO,
                ScopeOptions::default(),
                |ctx| {
                    ctx.component(ChildId::Static("b1"), FocusLeaf::enabled(), area);
                },
            );
        });
    };

    render(&mut driver, TabWrap::Escape);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("right"),
            ChildId::Static("b1"),
        ])))
    );

    render(&mut driver, TabWrap::Wrap);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Consumed
    );
}

#[test]
fn scope_only_intent_descends_to_the_first_enabled_leaf() {
    let mut state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("pane")]),
    };
    let mut driver = wrapping_focus_driver(10, 3);

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("pane"),
            Rect::ZERO,
            ScopeOptions::default(),
            |ctx| {
                ctx.component(ChildId::Static("disabled"), FocusLeaf::disabled(), area);
                ctx.component(ChildId::Static("enabled"), FocusLeaf::enabled(), area);
            },
        );
    });

    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(FocusTestMsg::Activated(vec![
            ChildId::Static("pane"),
            ChildId::Static("enabled"),
        ]))
    );

    state.focus = FocusState::intent([ChildId::Static("pane"), ChildId::Static("disabled")]);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Ignored
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("pane"),
            ChildId::Static("enabled"),
        ])))
    );
}

#[test]
fn focus_keys_resolve_relative_to_the_bubbling_scope() {
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("pane"), ChildId::Static("first")]),
    };
    let mut driver = wrapping_focus_driver(10, 3);

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("pane"),
            Rect::ZERO,
            ScopeOptions::default().focus_key('x', [ChildId::Static("second")]),
            |ctx| {
                ctx.component(ChildId::Static("first"), FocusLeaf::enabled(), area);
                ctx.component(ChildId::Static("second"), FocusLeaf::enabled(), area);
            },
        );
    });

    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Char('x'))), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([
            ChildId::Static("pane"),
            ChildId::Static("second"),
        ])))
    );

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("pane"),
            Rect::ZERO,
            ScopeOptions::default().focus_key('x', [ChildId::Static("second")]),
            |ctx| {
                ctx.component(
                    ChildId::Static("first"),
                    FocusLeaf::consuming_focus_key(),
                    area,
                );
                ctx.component(ChildId::Static("second"), FocusLeaf::enabled(), area);
            },
        );
    });
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Char('x'))), &state),
        EventResult::Consumed
    );
}

#[test]
fn focus_keys_normalize_chars_but_match_ctrl_and_alt_exactly() {
    let mut state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("first")]),
    };
    let mut driver = Driver::with(
        Ratcn::new()
            .focus(|state: &FocusTestState| &state.focus, FocusTestMsg::Focus)
            .focus_key('c', [ChildId::Static("second")])
            .focus_key(
                KeyChord::from('m').ctrl().alt(),
                [ChildId::Static("second")],
            ),
        10,
        2,
    );
    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.component(ChildId::Static("first"), FocusLeaf::enabled(), area);
        ctx.component(ChildId::Static("second"), FocusLeaf::enabled(), area);
    });

    let key = |code, ctrl, alt, shift| {
        Event::Key(KeyEvent {
            code,
            modifiers: Modifiers { ctrl, alt, shift },
        })
    };
    let second = FocusTestMsg::Focus(FocusState::intent([ChildId::Static("second")]));
    assert_eq!(
        driver.event(key(KeyCode::Char('C'), false, false, true), &state),
        EventResult::Emit(second)
    );
    assert_eq!(
        driver.event(key(KeyCode::Char('c'), true, false, false), &state),
        EventResult::Ignored
    );
    for (ctrl, alt) in [(false, false), (true, false), (false, true)] {
        assert_eq!(
            driver.event(key(KeyCode::Char('m'), ctrl, alt, false), &state),
            EventResult::Ignored
        );
    }
    assert!(matches!(
        driver.event(key(KeyCode::Char('m'), true, true, false), &state),
        EventResult::Emit(FocusTestMsg::Focus(_))
    ));

    state.focus = FocusState::intent([ChildId::Static("second")]);
    assert_eq!(
        driver.event(key(KeyCode::Char('C'), false, false, true), &state),
        EventResult::Consumed,
        "an already-satisfied focus shortcut must not emit redundant state"
    );
}

#[test]
fn invalid_inner_focus_key_falls_back_to_the_outer_binding() {
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("pane"), ChildId::Static("first")]),
    };
    let mut driver = Driver::with(
        Ratcn::new()
            .focus(|state: &FocusTestState| &state.focus, FocusTestMsg::Focus)
            .focus_key('x', [ChildId::Static("outside")]),
        10,
        3,
    );

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("pane"),
            Rect::ZERO,
            ScopeOptions::default().focus_key('x', [ChildId::Static("missing")]),
            |ctx| {
                ctx.component(ChildId::Static("first"), FocusLeaf::enabled(), area);
            },
        );
        ctx.component(ChildId::Static("outside"), FocusLeaf::enabled(), area);
    });

    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Char('x'))), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([ChildId::Static(
            "outside"
        ),])))
    );
}

#[test]
fn events_before_the_first_render_are_ignored() {
    let state = FocusTestState::default();
    let mut driver = focus_driver(10, 3);

    assert!(!driver.ratcn.has_rendered);

    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Ignored
    );

    let failed = catch_unwind(AssertUnwindSafe(|| {
        driver.render(&state, |_| panic!("first render failed"));
    }));
    assert!(failed.is_err());
    assert!(!driver.ratcn.has_rendered);

    driver.render(&state, |_| {});

    assert!(driver.ratcn.has_rendered);
}

#[test]
fn semantic_modal_before_the_first_render_still_ignores_events() {
    let mut state = ModalTestState::default();
    state
        .modals
        .open(ChildId::Static("dialog"), &mut state.focus)
        .expect("open modal");
    let mut driver: Driver<ModalTestState, ModalTestMsg> = Driver::with(
        Ratcn::new().modals(|state: &ModalTestState| &state.modals),
        5,
        2,
    );

    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Ignored
    );
}

#[test]
fn button_events_use_last_rendered_disabledness_until_redraw() {
    let mut state = ButtonTimingState::default();
    let mut driver = Driver::with(
        Ratcn::new().focus(
            |state: &ButtonTimingState| &state.focus,
            ButtonTimingMsg::Focus,
        ),
        10,
        3,
    );
    let enter = Event::Key(KeyEvent::new(KeyCode::Enter));

    render_timing_button(&mut driver, &state, || ButtonTimingMsg::Save);
    let EventResult::Emit(first) = driver.event(enter.clone(), &state) else {
        panic!("rendered enabled button did not emit");
    };
    assert!(update_button_timing(&mut state, first));

    let EventResult::Emit(second) = driver.event(enter.clone(), &state) else {
        panic!("old enabled declaration did not handle the second event");
    };
    assert!(!update_button_timing(&mut state, second));
    assert_eq!(state.accepted_saves, 1);

    render_timing_button(&mut driver, &state, || ButtonTimingMsg::Save);
    assert_eq!(driver.event(enter.clone(), &state), EventResult::Ignored);

    state.saving = false;
    assert_eq!(driver.event(enter, &state), EventResult::Ignored);
}

#[test]
fn failed_render_keeps_the_previous_button_declaration_interactive() {
    let mut state = ButtonTimingState::default();
    let mut driver = Driver::with(
        Ratcn::new().focus(
            |state: &ButtonTimingState| &state.focus,
            ButtonTimingMsg::Focus,
        ),
        10,
        3,
    );
    render_timing_button(&mut driver, &state, || ButtonTimingMsg::Save);
    state.saving = true;

    let result = catch_unwind(AssertUnwindSafe(|| {
        let area = driver.area();
        driver.render(&state, |ctx| {
            ctx.component(
                ChildId::Static("save"),
                Button::new("Replacement")
                    .disabled(true)
                    .on_press(|| ButtonTimingMsg::Replacement),
                area,
            );
            panic!("failed after staging replacement button");
        });
    }));

    assert!(result.is_err());
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(ButtonTimingMsg::Save)
    );
}

struct HoverFocusComposite;

impl Component<FocusTestState, FocusTestMsg> for HoverFocusComposite {
    fn declare(&mut self, ctx: &mut DeclareCtx<'_, FocusTestState, FocusTestMsg>) {
        let area = ctx.area();
        ctx.component(ChildId::Static("leaf"), FocusLeaf::enabled(), area);
    }

    fn scope_options(&self, _state: &FocusTestState) -> ScopeOptions {
        ScopeOptions::default()
    }
}

#[test]
fn focusable_decorative_scope_receives_mouse_focus_and_hover_context() {
    let rendered = Rc::new(RefCell::new(Vec::new()));
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("other")]),
    };
    let mut driver = Driver::with(
        Ratcn::new().focus(|state: &FocusTestState| &state.focus, FocusTestMsg::Focus),
        8,
        2,
    );
    let render = |driver: &mut Driver<FocusTestState, FocusTestMsg>, state: &FocusTestState| {
        driver.render(state, |ctx| {
            ctx.component(
                ChildId::Static("other"),
                FocusLeaf::enabled(),
                Rect::new(0, 0, 2, 2),
            );
            let rendered = Rc::clone(&rendered);
            ctx.scope(
                ChildId::Static("decoration"),
                Rect::new(3, 0, 5, 2),
                ScopeOptions::default().focusable(true),
                move |ctx| {
                    ctx.paint(move |ctx| {
                        rendered
                            .borrow_mut()
                            .push((ctx.hovered(), ctx.contains_hover()));
                    });
                },
            );
        });
    };

    render(&mut driver, &state);
    assert_eq!(
        driver.event(mouse(MouseKind::Moved, 4, 0), &state),
        EventResult::Consumed,
        "the decorative scope is a hover target, and the frame is now stale"
    );
    render(&mut driver, &state);
    // Frame one: not hovered. Frame two: the pointer rests on the scope,
    // and paint sees it.
    assert_eq!(*rendered.borrow(), [(false, false), (true, true)]);
    assert_eq!(
        driver.event(mouse(MouseKind::Down(MouseButton::Left), 4, 0), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([ChildId::Static(
            "decoration"
        )])))
    );
}

/// A focusable leaf that queues a paint thunk from its own declaration, so
/// a test can see which node a thunk's flags are read from.
struct ThunkProbe(FocusRenderLog);

impl Component<FocusTestState, FocusTestMsg> for ThunkProbe {
    fn declare(&mut self, ctx: &mut DeclareCtx<'_, FocusTestState, FocusTestMsg>) {
        let log = Rc::clone(&self.0);
        ctx.paint(move |ctx| {
            log.borrow_mut().push((ctx.focused(), ctx.contains_focus()));
        });
    }

    fn scope_options(&self, _state: &FocusTestState) -> ScopeOptions {
        ScopeOptions::default().focusable(true)
    }
}

/// Paint queued from a declaration belongs to *that* declaration — not to
/// the root, and not to the outermost scope it happens to sit inside.
///
/// The scope's thunk carries the `focus-within` signal a container paints
/// its border from, and the leaf's carries `focused`. Recording both is
/// what makes the attribution visible: the two disagree only because each
/// thunk is read from its own node.
#[test]
fn a_scope_thunk_reports_focus_within_its_subtree() {
    let state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("pane"), ChildId::Static("leaf")]),
    };
    let scope_flags = Rc::new(RefCell::new(Vec::new()));
    let leaf_flags = Rc::new(RefCell::new(Vec::new()));
    let mut driver = focus_driver(6, 1);

    let area = driver.area();
    driver.render(&state, |ctx| {
        let scope_flags = Rc::clone(&scope_flags);
        let leaf_flags = Rc::clone(&leaf_flags);
        ctx.scope(
            ChildId::Static("pane"),
            area,
            ScopeOptions::default(),
            move |ctx| {
                ctx.paint(move |ctx| {
                    scope_flags
                        .borrow_mut()
                        .push((ctx.focused(), ctx.contains_focus()));
                });
                ctx.component(ChildId::Static("leaf"), ThunkProbe(leaf_flags), area);
            },
        );
    });

    assert_eq!(
        *scope_flags.borrow(),
        [(false, true)],
        "the scope contains focus without being the focused leaf"
    );
    assert_eq!(
        *leaf_flags.borrow(),
        [(true, true)],
        "the leaf's own thunk is read from the leaf"
    );
}

#[test]
fn focus_path_validates_latest_surface_focusability_and_scope_descent() {
    let state = FocusTestState::default();
    let dynamic = ChildId::Dynamic(Arc::from("dynamic"));
    let mut driver = Driver::<FocusTestState, FocusTestMsg>::new(8, 2);
    assert!(
        driver
            .ratcn
            .focus_path(&[ChildId::Static("pane")])
            .is_none()
    );
    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("pane"),
            Rect::ZERO,
            ScopeOptions::default(),
            |ctx| {
                ctx.component(ChildId::Static("disabled"), FocusLeaf::disabled(), area);
                ctx.component(ChildId::Static("enabled"), FocusLeaf::enabled(), area);
            },
        );
        ctx.component(dynamic.clone(), FocusLeaf::enabled(), area);
    });

    assert_eq!(
        driver.ratcn.focus_path(&[ChildId::Static("pane")]),
        Some(FocusState::intent([
            ChildId::Static("pane"),
            ChildId::Static("enabled")
        ]))
    );
    assert!(
        driver
            .ratcn
            .focus_path(&[ChildId::Static("pane"), ChildId::Static("disabled")])
            .is_none()
    );
    assert_eq!(
        driver.ratcn.focus_path(std::slice::from_ref(&dynamic)),
        Some(FocusState::intent([dynamic.clone()]))
    );
    assert!(
        driver
            .ratcn
            .focus_path(&[ChildId::Static("missing")])
            .is_none()
    );

    driver.render(&state, |_| {});
    assert!(
        driver
            .ratcn
            .focus_path(std::slice::from_ref(&dynamic))
            .is_none()
    );
}

#[test]
fn collapsed_components_are_excluded_and_recover_when_geometry_reappears() {
    let mut state = FocusTestState {
        focus: FocusState::intent([ChildId::Static("width-zero")]),
    };
    let mut driver = focus_driver(8, 2);
    let render = |driver: &mut Driver<FocusTestState, FocusTestMsg>, recovered| {
        driver.render(&state, |ctx| {
            ctx.component(
                ChildId::Static("width-zero"),
                FocusLeaf::enabled(),
                if recovered {
                    Rect::new(0, 0, 1, 1)
                } else {
                    Rect::new(0, 0, 0, 1)
                },
            );
            ctx.component(
                ChildId::Static("height-zero"),
                FocusLeaf::enabled(),
                Rect::new(1, 0, 1, 0),
            );
            ctx.component(
                ChildId::Static("visible"),
                FocusLeaf::enabled(),
                Rect::new(2, 0, 1, 1),
            );
            ctx.scope(
                ChildId::Static("group"),
                Rect::ZERO,
                ScopeOptions::default(),
                |ctx| {
                    ctx.component(
                        ChildId::Static("child"),
                        FocusLeaf::enabled(),
                        Rect::new(4, 0, 1, 1),
                    );
                },
            );
        });
    };

    render(&mut driver, false);
    for id in ["width-zero", "height-zero"] {
        assert!(driver.ratcn.focus_path(&[ChildId::Static(id)]).is_none());
    }
    assert_eq!(
        driver.ratcn.focus_path(&[ChildId::Static("group")]),
        Some(FocusState::intent([
            ChildId::Static("group"),
            ChildId::Static("child")
        ]))
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Ignored,
        "a parked collapsed target must not activate"
    );
    assert_eq!(
        driver.event(mouse(MouseKind::Down(MouseButton::Left), 0, 0), &state),
        EventResult::Ignored,
        "collapsed geometry must not be a mouse target"
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([ChildId::Static(
            "visible"
        )])))
    );

    render(&mut driver, true);
    assert_eq!(
        driver.ratcn.focus_path(&[ChildId::Static("width-zero")]),
        Some(FocusState::intent([ChildId::Static("width-zero")]))
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(FocusTestMsg::Activated(vec![ChildId::Static("width-zero")]))
    );
    state.focus = FocusState::intent([ChildId::Static("visible")]);
    assert_eq!(
        driver.event(mouse(MouseKind::Down(MouseButton::Left), 0, 0), &state),
        EventResult::Emit(FocusTestMsg::Focus(FocusState::intent([ChildId::Static(
            "width-zero"
        )])))
    );
}

#[test]
fn zero_area_focusable_scope_groups_descendants_but_cannot_hold_focus_itself() {
    let state = FocusTestState::default();
    let mut driver = focus_driver(8, 2);

    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("empty"),
            Rect::ZERO,
            ScopeOptions::default().focusable(true),
            |_| {},
        );
        ctx.component(ChildId::Static("visible"), FocusLeaf::enabled(), area);
    });

    assert!(
        driver
            .ratcn
            .focus_path(&[ChildId::Static("empty")])
            .is_none()
    );
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Enter)), &state),
        EventResult::Emit(FocusTestMsg::Activated(vec![ChildId::Static("visible")]))
    );
}

#[test]
fn focus_path_rejects_inactive_layers_and_descends_in_active_modal() {
    let state = FocusTestState::default();
    let mut driver = Driver::<FocusTestState, FocusTestMsg>::new(8, 2);
    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.component(ChildId::Static("base"), FocusLeaf::enabled(), area);
        ctx.modal(ChildId::Static("lower"), HoverFocusComposite, area);
        ctx.modal(ChildId::Static("top"), HoverFocusComposite, area);
    });

    for inactive in [ChildId::Static("base"), ChildId::Static("lower")] {
        assert!(driver.ratcn.focus_path(&[inactive]).is_none());
    }
    assert_eq!(
        driver.ratcn.focus_path(&[ChildId::Static("top")]),
        Some(FocusState::intent([
            ChildId::Static("top"),
            ChildId::Static("leaf")
        ]))
    );
}

/// Two leaves inside a scope with `options`, then one leaf after it.
fn render_arrow_fixture(
    driver: &mut Driver<FocusTestState, FocusTestMsg>,
    state: &FocusTestState,
    options: &ScopeOptions,
) {
    let area = driver.area();
    driver.render(state, |ctx| {
        ctx.scope(ChildId::Static("row"), Rect::ZERO, options.clone(), |ctx| {
            ctx.component(ChildId::Static("a"), FocusLeaf::enabled(), area);
            ctx.component(ChildId::Static("b"), FocusLeaf::enabled(), area);
        });
        ctx.component(ChildId::Static("after"), FocusLeaf::enabled(), area);
    });
}

fn arrow_focus(path: &[&'static str]) -> FocusState {
    FocusState::intent(path.iter().copied().map(ChildId::Static))
}

fn moved_to(path: &[&'static str]) -> EventResult<FocusTestMsg> {
    EventResult::Emit(FocusTestMsg::Focus(arrow_focus(path)))
}

// Arrow traversal is opt-in: an app that reads unhandled arrows itself must
// keep receiving them until it asks for the runtime to take them.
#[test]
fn arrows_do_not_move_focus_unless_a_scope_opts_in() {
    let state = FocusTestState {
        focus: arrow_focus(&["row", "a"]),
    };
    let mut driver = focus_driver(10, 1);
    render_arrow_fixture(&mut driver, &state, &ScopeOptions::default());

    for code in [KeyCode::Down, KeyCode::Right, KeyCode::Up, KeyCode::Left] {
        assert_eq!(
            driver.event(Event::Key(KeyEvent::new(code)), &state),
            EventResult::Ignored
        );
    }
}

// The point of the option: an arrow takes the step Tab or Shift+Tab would
// take from the same place, so one order serves both ways of walking a UI.
#[test]
fn opted_in_arrows_take_the_same_step_as_tab_on_their_axis_only() {
    let cases = [
        (ArrowTraversal::Vertical, KeyCode::Down, KeyCode::Up),
        (ArrowTraversal::Horizontal, KeyCode::Right, KeyCode::Left),
    ];
    for (setting, forward, backward) in cases {
        let options = ScopeOptions::default().arrow_traversal(setting);
        let mut driver = focus_driver(10, 1);

        let on_a = FocusTestState {
            focus: arrow_focus(&["row", "a"]),
        };
        render_arrow_fixture(&mut driver, &on_a, &options);
        assert_eq!(
            driver.event(Event::Key(KeyEvent::new(forward)), &on_a),
            driver.event(Event::Key(KeyEvent::new(KeyCode::Tab)), &on_a),
        );
        assert_eq!(
            driver.event(Event::Key(KeyEvent::new(forward)), &on_a),
            moved_to(&["row", "b"])
        );

        let on_b = FocusTestState {
            focus: arrow_focus(&["row", "b"]),
        };
        render_arrow_fixture(&mut driver, &on_b, &options);
        assert_eq!(
            driver.event(Event::Key(KeyEvent::new(backward)), &on_b),
            moved_to(&["row", "a"])
        );

        // The other axis stays with the app.
        let other = if setting == ArrowTraversal::Vertical {
            [KeyCode::Right, KeyCode::Left]
        } else {
            [KeyCode::Down, KeyCode::Up]
        };
        for code in other {
            assert_eq!(
                driver.event(Event::Key(KeyEvent::new(code)), &on_b),
                EventResult::Ignored
            );
        }
    }
}

#[test]
fn both_axes_step_and_a_modified_arrow_is_left_alone() {
    let state = FocusTestState {
        focus: arrow_focus(&["row", "a"]),
    };
    let mut driver = focus_driver(10, 1);
    render_arrow_fixture(
        &mut driver,
        &state,
        &ScopeOptions::default().arrow_traversal(ArrowTraversal::Both),
    );

    for code in [KeyCode::Down, KeyCode::Right] {
        assert_eq!(
            driver.event(Event::Key(KeyEvent::new(code)), &state),
            moved_to(&["row", "b"])
        );
    }
    // Ctrl+Down, Alt+Down and Shift+Down are chords an app binds for other
    // things (move a row, extend a selection), so they never step focus.
    for modifiers in [
        Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        },
        Modifiers {
            alt: true,
            ..Modifiers::NONE
        },
        Modifiers {
            shift: true,
            ..Modifiers::NONE
        },
    ] {
        let key = KeyEvent {
            code: KeyCode::Down,
            modifiers,
        };
        assert_eq!(driver.event(Event::Key(key), &state), EventResult::Ignored);
    }
}

// Arrows follow Tab past the scope's ends too: they escape to the next
// sibling by default and cycle inside a scope that wraps.
#[test]
fn opted_in_arrows_honor_tab_wrap_at_the_scope_ends() {
    let state = FocusTestState {
        focus: arrow_focus(&["row", "b"]),
    };
    let mut driver = focus_driver(10, 1);

    let escaping = ScopeOptions::default().arrow_traversal(ArrowTraversal::Vertical);
    render_arrow_fixture(&mut driver, &state, &escaping);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Down)), &state),
        moved_to(&["after"])
    );

    let wrapping = ScopeOptions::default()
        .arrow_traversal(ArrowTraversal::Vertical)
        .tab_wrap(TabWrap::Wrap);
    render_arrow_fixture(&mut driver, &state, &wrapping);
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Down)), &state),
        moved_to(&["row", "a"])
    );
}

/// A focusable leaf that uses Down itself, as a list does.
struct ArrowConsumer;

impl Component<FocusTestState, FocusTestMsg> for ArrowConsumer {
    fn declare(&mut self, _ctx: &mut DeclareCtx<'_, FocusTestState, FocusTestMsg>) {}

    fn paint(&mut self, _ctx: &mut PaintCtx<'_, FocusTestState>) {}

    fn handle_event(
        &mut self,
        event: &Event,
        _state: &FocusTestState,
        _ctx: &mut EventCtx<'_>,
    ) -> EventResult<FocusTestMsg> {
        match event {
            Event::Key(key) if key.code == KeyCode::Down => EventResult::Consumed,
            _ => EventResult::Ignored,
        }
    }

    fn scope_options(&self, _state: &FocusTestState) -> ScopeOptions {
        ScopeOptions::default().focusable(true)
    }
}

// A list or text input inside an opted-in scope must keep its own arrows;
// only a key nothing handled becomes a focus step.
#[test]
fn a_component_that_handles_an_arrow_keeps_it_inside_an_opted_in_scope() {
    let state = FocusTestState {
        focus: arrow_focus(&["row", "list"]),
    };
    let mut driver = focus_driver(10, 1);
    let area = driver.area();
    driver.render(&state, |ctx| {
        ctx.scope(
            ChildId::Static("row"),
            Rect::ZERO,
            ScopeOptions::default().arrow_traversal(ArrowTraversal::Vertical),
            |ctx| {
                ctx.component(ChildId::Static("list"), ArrowConsumer, area);
                ctx.component(ChildId::Static("b"), FocusLeaf::enabled(), area);
            },
        );
    });

    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Down)), &state),
        EventResult::Consumed
    );
    // Up is not the list's, so it steps back; with nothing before the list
    // and no wrapping it escapes, exactly as Shift+Tab does there.
    assert_eq!(
        driver.event(Event::Key(KeyEvent::new(KeyCode::Up)), &state),
        driver.event(Event::Key(KeyEvent::new(KeyCode::BackTab)), &state),
    );
}

// The root setting covers the whole app, and a scope outside the one holding
// focus grants nothing.
#[test]
fn the_root_setting_applies_everywhere_and_a_sibling_scope_setting_does_not() {
    let state = FocusTestState {
        focus: arrow_focus(&["after"]),
    };

    let mut scoped = focus_driver(10, 1);
    render_arrow_fixture(
        &mut scoped,
        &state,
        &ScopeOptions::default().arrow_traversal(ArrowTraversal::Both),
    );
    assert_eq!(
        scoped.event(Event::Key(KeyEvent::new(KeyCode::Up)), &state),
        EventResult::Ignored,
        "focus sits outside the opted-in scope"
    );

    let mut rooted = Driver::with(
        Ratcn::new()
            .focus(|state: &FocusTestState| &state.focus, FocusTestMsg::Focus)
            .arrow_traversal(ArrowTraversal::Vertical),
        10,
        1,
    );
    render_arrow_fixture(&mut rooted, &state, &ScopeOptions::default());
    assert_eq!(
        rooted.event(Event::Key(KeyEvent::new(KeyCode::Up)), &state),
        moved_to(&["row", "b"])
    );
}
