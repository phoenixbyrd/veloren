use crate::ui::ice as ui;
use iced::{Button, Element, Length, button::State};
use ui::{
    style::button::Style,
    widget::{AspectRatioContainer, FillText},
};

pub fn neat_button<M: Clone + 'static>(
    state: &mut State,
    label: impl Into<String>,
    fill_fraction: f32,
    button_style: Style,
    message: Option<M>,
) -> Element<'_, M, ui::IcedRenderer> {
    let button = Button::new(state, FillText::new(label).fill_fraction(fill_fraction))
        .height(Length::Fill)
        .width(Length::Fill)
        .style(button_style);

    let button = match message {
        Some(message) => button.on_press(message),
        None => button,
    };

    let container = AspectRatioContainer::new(button);
    // Android: taller buttons than the desktop image ratio
    // (106x26) so menu targets are finger-sized; the parchment
    // texture stretches vertically.
    #[cfg(target_os = "android")]
    let container = container.ratio(2.6);
    #[cfg(not(target_os = "android"))]
    let container = match button_style.active().0 {
        Some((img, _)) => container.ratio_of_image(img),
        None => container,
    };

    container.into()
}
