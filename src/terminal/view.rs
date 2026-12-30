use super::*;
use vt100::{Color as Ansi, CursorStyle as Style};
const PALETTE: [u32; 16] = [
    0x222635, 0xf37383, 0x8bd9a6, 0xf5cb78, 0x77a8fa, 0xc592f6, 0x6bccda, 0xd6d9e8, 0x777f9b,
    0xff99a5, 0xa9f5c3, 0xffe8a2, 0x9fc6ff, 0xe3bdff, 0x8fe9f6, 0xffffff,
];
fn color(code: Ansi, fallback: Color) -> Color {
    match code {
        Ansi::Default => fallback,
        Ansi::Rgb(r, g, b) => Color([r as f32 / 255., g as f32 / 255., b as f32 / 255., 1.]),
        Ansi::Idx(index @ 0..=15) => rgb(PALETTE[index as usize]),
        Ansi::Idx(index @ 232..=255) => {
            let l = (8. + (index - 232) as f32 * 10.) / 255.;
            Color([l, l, l, 1.])
        }
        Ansi::Idx(index) => {
            let i = index - 16;
            let level = |n: u8| {
                if n == 0 {
                    0.
                } else {
                    (55. + n as f32 * 40.) / 255.
                }
            };
            Color([level(i / 36), level((i / 6) % 6), level(i % 6), 1.])
        }
    }
}
pub(super) fn view(term: Terminal, p: Props) -> Element {
    let options = p.clone();
    let input = term.clone();
    let font = p.positive("font_size", 13.).clamp(5., 180.);
    let height = (font * p.positive("line_height", 1.3)).max(font);
    let mut font_style = TextStyle::new(font, rgb(0xdee6f2)).mono().single_line();
    if !matches!(p.string("font_family"), "" | "monospace") {
        font_style.family = p.string("font_family").into();
    }
    font_style.line_height = height;
    let bg = rgb(0x0d111b);
    let focus = p.boolean("keyboard");
    div()
        .tag("terminal")
        .h(260.)
        .min_w(0.)
        .p(p.number("padding"))
        .clip()
        .bg(bg)
        .corners(crate::components::shared::corners(&p, 0.))
        .cursor(Cursor::Text)
        .when(focus, Element::editable)
        .ime_enabled(p.boolean("ime_enabled"))
        .on_event(move |c, event| input::handle(&input, &options, c, event))
        .paint(move |c| {
            let width = c
                .text
                .layout(&Text::styled("M", font_style.clone()), None)
                .size
                .x
                .max(1.);
            let cell = vec2(width, height);
            c.state.signal("term-metrics", cell).set(cell);
            let cols = p.positive("cols", (c.content.w / width).floor()) as u16;
            let rows = p.positive("rows", (c.content.h / height).floor()) as u16;
            if let Err(err) = term.resize(cols, rows) {
                c.canvas
                    .label(c.content.origin(), err.to_string(), font, c.theme.danger);
                return;
            }
            let selected = c
                .state
                .signal("term-selection", input::Selection::None)
                .get();
            let preedit = c.state.signal("term-composition", String::new()).get();
            c.canvas.clip(c.content);
            let start = c.content.origin();
            term.screen(|screen| {
                let (rows, cols) = screen.size();
                let cursor = screen.cursor_position();
                let visible =
                    c.interaction.focused && !screen.hide_cursor() && screen.scrollback() == 0;
                let style = screen.cursor_style();
                let blink = !matches!(
                    style,
                    Style::SteadyBlock | Style::SteadyUnderline | Style::SteadyVerticalBar
                );
                if visible && blink {
                    c.repaint_after(0.5 - (c.time % 0.5));
                }
                let on = visible && (!blink || c.time % 1. < 0.5);
                let default = p.string("cursor");
                for r in 0..rows.get() {
                    let y = start.y + r as f32 * height;
                    if y >= c.content.bottom() {
                        break;
                    }
                    for col in 0..cols.get() {
                        let x = start.x + col as f32 * width;
                        if x >= c.content.right() {
                            break;
                        }
                        let Some(ch) = screen.cell(r, col) else {
                            continue;
                        };
                        if ch.is_wide_continuation() {
                            continue;
                        }
                        let area =
                            Rect::new(x, y, if ch.is_wide() { width * 2. } else { width }, height);
                        let mut fg = color(ch.fgcolor(), font_style.color.unwrap());
                        let mut fill = color(ch.bgcolor(), bg);
                        if ch.inverse() {
                            std::mem::swap(&mut fg, &mut fill);
                        }
                        if selected.is_some_and(|(a, b)| {
                            a != b && (a.min(b)..=a.max(b)).contains(&(r, col))
                        }) {
                            fill = fill.mix(c.theme.primary, 0.46);
                        }
                        if fill != bg {
                            c.canvas.rect(area, 0., fill);
                        }
                        if cursor == (r, col) && visible {
                            c.ime_rect(area);
                            if on && default != "hidden" {
                                let mut box_ = area;
                                if matches!(style, Style::BlinkUnderline | Style::SteadyUnderline)
                                    || style == Style::Default && default == "underline"
                                {
                                    box_.y = area.bottom() - 2.;
                                    box_.h = 2.;
                                } else if matches!(
                                    style,
                                    Style::BlinkVerticalBar | Style::SteadyVerticalBar
                                ) || style == Style::Default
                                    && matches!(default, "bar" | "line")
                                {
                                    box_.w = 2.;
                                } else {
                                    fg = bg;
                                }
                                c.canvas.rect(box_, 0., rgb(0xdbedff));
                            }
                        }
                        if !ch.has_contents() {
                            continue;
                        }
                        let mut style = font_style.clone();
                        if ch.bold() {
                            style.weight = 700;
                        }
                        if ch.dim() {
                            fg = fg.opacity(0.58);
                        }
                        style.color = Some(fg);
                        style.italic = ch.italic();
                        if ch.underline() {
                            c.canvas
                                .rect(Rect::new(x, area.bottom() - 2., area.w, 1.), 0., fg);
                        }
                        c.canvas.text(area, Text::styled(ch.contents(), style), fg);
                    }
                }
                if !preedit.is_empty() && visible {
                    let pos = start + cell * vec2(cursor.1 as f32, cursor.0 as f32);
                    let text = Text::styled(preedit.as_str(), font_style.clone());
                    let area = Rect::new(pos.x, pos.y, c.text.layout(&text, None).size.x, height);
                    c.canvas.rect(area, 1., bg);
                    c.canvas.text(area, text, rgb(0xdee6f2));
                    c.canvas.line(
                        vec2(pos.x, area.bottom()),
                        vec2(area.right(), area.bottom()),
                        1.,
                        c.theme.primary,
                    );
                }
            });
        })
}
