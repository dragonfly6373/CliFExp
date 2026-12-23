#[derive(Debug, Default)]
struct Segment {
    text: String,
    active: bool,
}

#[derive(Debug, Default)]
pub(super) struct Field {
    segments: Vec<Segment>,
    pub(super) real: bool,
}

impl Field {
    pub(super) fn push(&mut self, text: &str, active: bool) {
        self.real = true;
        match self.segments.last_mut() {
            Some(last) if last.active == active => last.text.push_str(text),
            _ => self.segments.push(Segment {
                text: text.to_owned(),
                active,
            }),
        }
    }

    pub(super) fn text(&self) -> String {
        self.segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect()
    }

    pub(super) fn has_glob(&self) -> bool {
        self.segments
            .iter()
            .filter(|segment| segment.active)
            .any(|segment| {
                let chars: Vec<char> = segment.text.chars().collect();
                chars.iter().enumerate().any(|(i, c)| match c {
                    '*' | '?' => true,
                    '[' => class_end(&chars, i).is_some(),
                    _ => false,
                })
            })
    }

    pub(super) fn pattern(&self) -> String {
        let mut out = String::new();
        for segment in &self.segments {
            if segment.active {
                push_active(&mut out, &segment.text);
            } else {
                for c in segment.text.chars() {
                    push_escaped(&mut out, c);
                }
            }
        }
        out
    }
}

fn push_active(out: &mut String, text: &str) {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        match c {
            '[' => {
                if let Some(end) = class_end(&chars, i) {
                    out.extend(&chars[i..=end]);
                    i = end;
                } else {
                    push_escaped(out, c);
                }
            }
            ']' | '{' | '}' => push_escaped(out, c),
            _ => out.push(c),
        }
        i += 1;
    }
}

fn push_escaped(out: &mut String, c: char) {
    if matches!(c, '*' | '?' | '[' | ']' | '{' | '}') {
        out.push('[');
        out.push(c);
        out.push(']');
    } else {
        out.push(c);
    }
}

fn class_end(chars: &[char], open: usize) -> Option<usize> {
    let mut i = open + 1;
    if matches!(chars.get(i), Some('!' | '^')) {
        i += 1;
    }
    if chars.get(i) == Some(&']') {
        i += 1;
    }
    chars[i.min(chars.len())..]
        .iter()
        .position(|&c| c == ']')
        .map(|offset| i + offset)
}

#[must_use]
pub(super) fn literal_component(component: &str) -> Option<String> {
    let chars: Vec<char> = component.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        match c {
            '*' | '?' => return None,
            '[' => match (chars.get(i + 1), chars.get(i + 2)) {
                (Some(&inner), Some(']')) if inner != '!' && inner != '^' => {
                    out.push(inner);
                    i += 2;
                }
                _ => return None,
            },
            _ => out.push(c),
        }
        i += 1;
    }
    Some(out)
}
