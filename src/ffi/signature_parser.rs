#[derive(Debug, Clone, PartialEq)]
pub enum ExternType {
    Named(String),                     // int, float, Vec2, etc.
    Struct(Vec<(ExternType, String)>), // struct { int x, int y }
    Pointer(Box<ExternType>),          // optional: *int, *struct { ... }
	#[allow(unused)]
    Array(Box<ExternType>, usize),     // optional: [int; 4]
}

impl Default for ExternType {
    fn default() -> Self {
        ExternType::Named("void".into())
    }
}

impl ToString for ExternType {
    fn to_string(&self) -> String {
        match self {
            ExternType::Named(x) => x.into(),
            ExternType::Struct(fields) => {
                format!(
                    "struct {{{}}}",
                    fields
                        .iter()
                        .map(|(field_type, name)| { format!("{} {name}", field_type.to_string()) })
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
            ExternType::Pointer(ty) => format!("*{}", ty.to_string()),
            ExternType::Array(ty, len) => format!("[{}; {len}]", ty.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExternFn {
    pub name: String,
    pub alias: Option<String>,
    pub params: Vec<ExternType>,
    pub return_type: Option<ExternType>,
	pub is_const: bool,
}

impl ExternFn {
    pub fn build_signature(&self) -> String {
        let ret = self
            .return_type
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_else(|| ExternType::default().to_string());

        format!(
            "({}) -> {}",
            self.params
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            ret
        )
    }
}
