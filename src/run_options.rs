use crate::{app::Form, repository::GITHUB_TOKEN_ENV, texts::t};

/// Arguments and environment supplied for one confirmed script.
#[derive(Clone, Default)]
pub struct RunOptions {
    pub arguments: Vec<String>,
    pub environment: Vec<(String, String)>,
}

impl RunOptions {
    pub fn len(&self) -> usize {
        self.arguments.len() + self.environment.len()
    }

    pub fn summary(&self) -> String {
        if self.len() == 0 {
            return String::new();
        }
        (t().option_counts)(self.arguments.len(), self.environment.len())
    }
}

pub enum FieldKind {
    Argument,
    Name,
    Value(String),
}

pub struct OptionField {
    pub kind: FieldKind,
    pub form: Form,
}

pub struct OptionsEditor {
    pub options: RunOptions,
    pub cursor: usize,
    pub field: Option<OptionField>,
}

impl OptionsEditor {
    pub fn new(options: RunOptions) -> Self {
        Self {
            options,
            cursor: 0,
            field: None,
        }
    }

    pub fn edit(&mut self, kind: FieldKind) {
        self.field = Some(OptionField {
            kind,
            form: Form::default(),
        });
    }

    pub fn submit(&mut self) {
        let Some(field) = &mut self.field else { return };
        if field.form.problem.is_some() {
            return;
        }
        match &field.kind {
            FieldKind::Argument => {
                self.cursor = self.options.arguments.len();
                self.options.arguments.push(field.form.input.take());
            }
            FieldKind::Name => {
                let name = &field.form.input.text;
                if !valid_environment_name(name) {
                    field.form.problem = Some(t().bad_environment_name.problem());
                    return;
                }
                let name = field.form.input.take();
                self.edit(FieldKind::Value(name));
                return;
            }
            FieldKind::Value(name) => {
                let value = field.form.input.take();
                let environment = &mut self.options.environment;
                let same_name =
                    |key: &str| key == name || (cfg!(windows) && key.eq_ignore_ascii_case(name));
                let index = environment.iter().position(|(key, _)| same_name(key));
                self.cursor = self.options.arguments.len() + index.unwrap_or(environment.len());
                if let Some(index) = index {
                    environment[index].1 = value;
                } else {
                    environment.push((name.clone(), value));
                }
            }
        }
        self.field = None;
    }

    pub fn remove(&mut self) {
        let arguments = self.options.arguments.len();
        if self.cursor < arguments {
            self.options.arguments.remove(self.cursor);
        } else if self.cursor < self.options.len() {
            self.options.environment.remove(self.cursor - arguments);
        }
        self.cursor = self.cursor.min(self.options.len().saturating_sub(1));
    }
}

fn valid_environment_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !name.eq_ignore_ascii_case(GITHUB_TOKEN_ENV)
}
