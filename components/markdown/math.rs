//! Small native math layout. Unknown control sequences remain visible.
use super::*;
use std::iter::Peekable;
use std::str::Chars;
fn symbol(command: &str) -> Option<&'static str> {
    Some(match command {
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ε",
        "theta" => "θ",
        "phi" => "φ",
        "lambda" => "λ",
        "mu" => "μ",
        "omega" => "ω",
        "sigma" => "σ",
        "pi" => "π",
        "rho" => "ρ",
        "xi" => "ξ",
        "tau" => "τ",
        "psi" => "ψ",
        "eta" => "η",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Sigma" => "Σ",
        "Omega" => "Ω",
        "infty" => "∞",
        "sum" => "∑",
        "int" => "∫",
        "prod" => "∏",
        "le" | "leq" => "≤",
        "ge" | "geq" => "≥",
        "ne" | "neq" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "times" => "×",
        "div" => "÷",
        "pm" => "±",
        "cdot" => "·",
        "partial" => "∂",
        "nabla" => "∇",
        "in" => "∈",
        "notin" => "∉",
        "forall" => "∀",
        "exists" => "∃",
        "to" | "rightarrow" => "→",
        "leftarrow" => "←",
        "Rightarrow" => "⇒",
        "sqrt" => "√",
        "ldots" | "dots" => "…",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "log" => "log",
        "ln" => "ln",
        "lim" => "lim",
        "left" | "right" | "text" | "mathrm" => "",
        "quad" => "  ",
        "qquad" => "    ",
        _ => return None,
    })
}
pub(super) fn script(s: &str, upper: bool) -> String {
    let keys = "0123456789+-=()in";
    let values = if upper {
        "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁱⁿ"
    } else {
        "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ᵢₙ"
    };
    s.chars()
        .map(|c| {
            keys.find(c)
                .and_then(|i| values.chars().nth(i))
                .unwrap_or(c)
        })
        .collect()
}
fn group(chars: &mut Peekable<Chars<'_>>) -> String {
    if chars.peek() != Some(&'{') {
        return chars.next().into_iter().collect();
    }
    chars.next();
    let mut depth = 1;
    let mut out = String::new();
    for c in chars.by_ref() {
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        out.push(c);
    }
    out
}
pub(super) fn inline(s: &str) -> String {
    let mut chars = s.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let mut cmd = String::new();
                while let Some(x) = chars.next_if(|x| x.is_ascii_alphabetic()) {
                    cmd.push(x);
                }
                if cmd == "frac" {
                    out.push_str(&group(&mut chars));
                    out.push('⁄');
                    out.push_str(&group(&mut chars));
                } else if let Some(v) = symbol(&cmd) {
                    out.push_str(v);
                } else if cmd.is_empty() {
                    out.push(chars.next().unwrap_or(' '));
                } else {
                    out.push('\\');
                    out.push_str(&cmd);
                }
            }
            '^' | '_' => out.push_str(&script(&group(&mut chars), c == '^')),
            '{' | '}' => (),
            _ => out.push(c),
        }
    }
    out
}
pub(super) fn display(source: &str, size: f32, t: Theme) -> Element {
    let mut line = row().tag("math").center().gap(4.).py(10.).wrap();
    let mut source = source.trim();
    let label = |v: &str| {
        text(inline(v))
            .text_size(size)
            .text_color(t.fg)
            .text_align(TextAlign::Center)
    };
    while let Some((before, after)) = source.split_once("\\frac") {
        if !before.is_empty() {
            line = line.child(label(before));
        }
        let mut it = after.trim_start().chars().peekable();
        let a = group(&mut it);
        let b = group(&mut it);
        line = line.child(
            col()
                .px(2.)
                .child(label(&a))
                .child(div().h(1.).bg(t.fg))
                .child(label(&b)),
        );
        let remaining = it.collect::<String>().len();
        source = &after[after.len() - remaining..];
    }
    if !source.is_empty() {
        line = line.child(label(source));
    }
    line
}
