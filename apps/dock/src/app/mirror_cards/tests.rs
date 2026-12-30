use super::*;

fn disabled() -> Config {
    Config {
        weather: false,
        menu_bar_weather: false,
        dock_clock: false,
        dock_music: false,
        dock_usage: false,
        dock_system_monitor: false,
        dock_shelf: false,
        dock_status: false,
        dock_quote: false,
        dock_accessories: false,
        ..Config::default()
    }
}

#[test]
fn mfw7_dispatch_matches_layout_configuration_and_cleans_up_exactly_once() {
    for widget in DockWidget::ALL {
        let mut config = disabled();
        let mut dispatch = CardDispatch::default();
        assert_eq!(dispatch.schedule(&config, false, true, true), 0);
        match widget {
            DockWidget::Clock => config.dock_clock = true,
            DockWidget::Weather => config.weather = true,
            DockWidget::Media => config.dock_music = true,
            DockWidget::Usage => config.dock_usage = true,
            DockWidget::Monitor => config.dock_system_monitor = true,
            DockWidget::Shelf => config.dock_shelf = true,
            DockWidget::Status => config.dock_status = true,
            DockWidget::Quote => {
                config.dock_quote = true;
                assert_eq!(dispatch.schedule(&config, false, true, true), 0);
                config.quotes.push("test".to_owned());
            }
            DockWidget::Accessories => config.dock_accessories = true,
            DockWidget::Unknown => unreachable!(),
        }
        assert_eq!(config.dock_widgets(), [widget]);
        assert_eq!(SYNC_ORDER.iter().filter(|w| **w == widget).count(), 1);
        for (awake, frame, required) in [
            (true, true, true),
            (true, true, true),
            (false, true, true),
            (false, true, false),
            (false, false, true),
            (true, true, true),
        ] {
            assert_eq!(
                dispatch.schedule(&config, false, awake, frame),
                if required { bit(widget) } else { 0 },
                "{widget:?}"
            );
        }
        assert_eq!(
            dispatch.schedule(&disabled(), false, false, true),
            bit(widget)
        );
        assert_eq!(dispatch.schedule(&disabled(), false, true, true), 0);
    }
}

#[test]
fn mfw7_focus_and_bar_forecast_are_demand_even_without_widget_preferences() {
    let mut dispatch = CardDispatch::default();
    let mut config = disabled();
    config.menu_bar = true;
    config.menu_bar_weather = true;
    assert_eq!(
        dispatch.schedule(&config, false, false, false),
        bit(DockWidget::Weather)
    );
    config.menu_bar = false;
    assert_eq!(
        dispatch.schedule(&config, true, true, true),
        bit(DockWidget::Quote) | bit(DockWidget::Weather)
    );
    assert_eq!(
        dispatch.schedule(&config, true, true, true),
        bit(DockWidget::Quote)
    );
    assert_eq!(
        dispatch.schedule(&config, false, true, true),
        bit(DockWidget::Quote)
    );
    assert_eq!(dispatch.schedule(&config, false, true, true), 0);
}
