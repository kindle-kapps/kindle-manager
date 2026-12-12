use crate::{messages::Code, Result};
use mlua::{ChunkMode, HookTriggers, Lua, LuaOptions, StdLib, Table, VmState};
use serde_json::Value;
use std::collections::BTreeMap;

pub type Values = BTreeMap<String, Value>;

pub fn state() -> Result<Lua> {
    let lua =
        Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| Code::LuaRuntime.message().with("detail", e.to_string()))?;
    lua.set_memory_limit(32 * 1024 * 1024)
        .map_err(|e| Code::LuaRuntime.message().with("detail", e.to_string()))?;
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(120_000),
        |_, _| {
            Err::<VmState, _>(mlua::Error::external(Code::LuaInstructionLimit.message()))
        },
    )
    .map_err(|e| Code::LuaRuntime.message().with("detail", e.to_string()))?;
    Ok(lua)
}

pub fn table(lua: &Lua, data: &[u8]) -> Result<Table> {
    let env = lua.create_table().map_err(|e| Code::LuaRuntime.message().with("detail", e.to_string()))?;
    lua.load(data)
        .set_mode(ChunkMode::Text)
        .set_environment(env)
        .eval()
        .map_err(|e| {
            Code::KoreaderLuaInvalid.message().caused_by(&e).into()
        })
}

pub fn eval(data: &[u8]) -> Result<Values> {
    let lua = state()?;
    let table = table(&lua, data)?;
    use mlua::LuaSerdeExt;
    lua.from_value(mlua::Value::Table(table))
        .map_err(|e| Code::LuaRuntime.message().with("detail", e.to_string()).into())
}

pub fn literal(value: &Value) -> Result<String> {
    Ok(match value {
        Value::Null => "nil".into(),
        Value::Bool(v) => v.to_string(),
        Value::Number(v) => v.to_string(),
        Value::String(v) => string(v),
        Value::Array(values) => format!(
            "{{ {} }}",
            values
                .iter()
                .map(literal)
                .collect::<Result<Vec<_>>>()?
                .join(", ")
        ),
        Value::Object(values) => format!(
            "{{ {} }}",
            values
                .iter()
                .map(|(key, value)| Ok(format!("[{}] = {}", string(key), literal(value)?)))
                .collect::<Result<Vec<_>>>()?
                .join(", ")
        ),
    })
}

pub fn string(input: &str) -> String {
    let mut value = String::from("\"");
    for ch in input.chars() {
        match ch {
            '"' => value.push_str("\\\""),
            '\\' => value.push_str("\\\\"),
            '\n' => value.push_str("\\n"),
            '\r' => value.push_str("\\r"),
            '\t' => value.push_str("\\t"),
            ch if ch.is_ascii_control() => value.push_str(&format!("\\{:03}", ch as u32)),
            _ => value.push(ch),
        }
    }
    value.push('"');
    value
}

pub fn serialize(values: &Values) -> Result<Vec<u8>> {
    let value = serde_json::to_value(values)?;
    let bytes = format!("return {}\n", literal(&value)?).into_bytes();
    eval(&bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn instruction_limit_keeps_its_code() {
        let error = super::eval(b"while true do end").err().expect("must stop");
        let failure = crate::messages::Failure::from_error(error);
        let value = serde_json::to_value(failure).unwrap();
        assert_eq!(value["cause"]["code"], "lua_instruction_limit");
    }
}
