use super::*;

pub(super) fn apply_unary(
    operator: &str,
    value: Value,
    expression: &Expression,
) -> Result<Value, Diagnostic> {
    match (operator, value) {
        ("+", value @ Value::Integer(_)) | ("+", value @ Value::Real(_)) => Ok(value),
        ("-", Value::Integer(value)) => value
            .checked_neg()
            .map(Value::Integer)
            .ok_or_else(|| runtime_error(expression, "estouro na operação inteira")),
        ("-", Value::Real(value)) => checked_real(-value, expression),
        ("nao", Value::Logical(value)) => Ok(Value::Logical(!value)),
        ("+" | "-", value) => Err(runtime_error(
            expression,
            &format!(
                "o operador '{operator}' exige um número, recebeu {}",
                value.type_name()
            ),
        )),
        ("nao", value) => Err(runtime_error(
            expression,
            &format!(
                "o operador 'nao' exige um valor lógico, recebeu {}",
                value.type_name()
            ),
        )),
        _ => Err(runtime_error(expression, "operador unário desconhecido")),
    }
}

pub(super) fn apply_binary(
    left: Value,
    operator: &str,
    right: Value,
    expression: &Expression,
    max_string_bytes: usize,
) -> Result<Value, Diagnostic> {
    if matches!(operator, "=" | "<>" | "<" | "<=" | ">" | ">=") {
        return compare_values(left, operator, right, expression);
    }
    if matches!(operator, "e" | "ou" | "xou") {
        let (Value::Logical(left), Value::Logical(right)) = (left, right) else {
            return Err(runtime_error(
                expression,
                "operadores lógicos exigem valores lógicos",
            ));
        };
        return Ok(Value::Logical(match operator {
            "e" => left && right,
            "ou" => left || right,
            "xou" => left ^ right,
            _ => unreachable!(),
        }));
    }
    if operator == "+" {
        if let (Value::Text(left), Value::Text(right)) = (&left, &right) {
            let length = left
                .len()
                .checked_add(right.len())
                .ok_or_else(|| runtime_error(expression, "texto concatenado excede o limite"))?;
            if length > max_string_bytes {
                return Err(runtime_error(
                    expression,
                    &format!("texto concatenado excede o limite de {max_string_bytes} bytes"),
                ));
            }
            return Ok(Value::Text(format!("{left}{right}")));
        }
    }

    match (left, right) {
        (Value::Integer(left), Value::Integer(right)) => match operator {
            "+" => left
                .checked_add(right)
                .map(Value::Integer)
                .ok_or_else(|| runtime_error(expression, "estouro na operação inteira")),
            "-" => left
                .checked_sub(right)
                .map(Value::Integer)
                .ok_or_else(|| runtime_error(expression, "estouro na operação inteira")),
            "*" => left
                .checked_mul(right)
                .map(Value::Integer)
                .ok_or_else(|| runtime_error(expression, "estouro na operação inteira")),
            "/" if right != 0 => checked_real(left as f64 / right as f64, expression),
            "/" => Err(runtime_error(expression, "divisão por zero")),
            "\\" if right != 0 => left
                .checked_div(right)
                .map(Value::Integer)
                .ok_or_else(|| runtime_error(expression, "estouro na operação inteira")),
            "\\" => Err(runtime_error(expression, "divisão por zero")),
            "mod" | "%" if right != 0 => left
                .checked_rem(right)
                .map(Value::Integer)
                .ok_or_else(|| runtime_error(expression, "estouro na operação inteira")),
            "mod" | "%" => Err(runtime_error(expression, "divisão por zero")),
            "^" if right >= 0 => u32::try_from(right)
                .ok()
                .and_then(|exponent| left.checked_pow(exponent))
                .map(Value::Integer)
                .ok_or_else(|| runtime_error(expression, "estouro na potência inteira")),
            "^" => checked_real((left as f64).powf(right as f64), expression),
            _ => Err(runtime_error(expression, "operador numérico desconhecido")),
        },
        (left, right) if is_numeric(&left) && is_numeric(&right) => {
            if matches!(operator, "\\" | "mod" | "%") {
                return Err(runtime_error(
                    expression,
                    &format!("o operador '{operator}' exige operandos inteiros"),
                ));
            }
            let left = as_real(&left);
            let right = as_real(&right);
            if matches!(operator, "/" | "\\" | "mod" | "%") && right == 0.0 {
                return Err(runtime_error(expression, "divisão por zero"));
            }
            let result = match operator {
                "+" => left + right,
                "-" => left - right,
                "*" => left * right,
                "/" | "\\" => left / right,
                "mod" | "%" => left % right,
                "^" => left.powf(right),
                _ => return Err(runtime_error(expression, "operador numérico desconhecido")),
            };
            checked_real(result, expression)
        }
        (left, right) => Err(runtime_error(
            expression,
            &format!(
                "o operador '{operator}' não aceita {} e {}",
                left.type_name(),
                right.type_name()
            ),
        )),
    }
}

pub(super) fn compare_values(
    left: Value,
    operator: &str,
    right: Value,
    expression: &Expression,
) -> Result<Value, Diagnostic> {
    let ordering = match (&left, &right) {
        (Value::Integer(left), Value::Integer(right)) => Some(left.cmp(right)),
        (Value::Real(left), Value::Real(right)) => left.partial_cmp(right),
        (Value::Text(left), Value::Text(right)) if left.is_ascii() && right.is_ascii() => Some(
            left.bytes()
                .map(|byte| byte.to_ascii_lowercase())
                .cmp(right.bytes().map(|byte| byte.to_ascii_lowercase())),
        ),
        (Value::Text(left), Value::Text(right)) => {
            Some(left.to_lowercase().cmp(&right.to_lowercase()))
        }
        (Value::Logical(left), Value::Logical(right)) => Some(left.cmp(right)),
        _ => None,
    }
    .ok_or_else(|| {
        runtime_error(
            expression,
            &format!(
                "não é possível comparar {} e {}",
                left.type_name(),
                right.type_name()
            ),
        )
    })?;
    let result = match operator {
        "=" => ordering == Ordering::Equal,
        "<>" => ordering != Ordering::Equal,
        "<" => ordering == Ordering::Less,
        "<=" => ordering != Ordering::Greater,
        ">" => ordering == Ordering::Greater,
        ">=" => ordering != Ordering::Less,
        _ => unreachable!("only comparison operators enter this function"),
    };
    Ok(Value::Logical(result))
}

fn is_numeric(value: &Value) -> bool {
    matches!(value, Value::Integer(_) | Value::Real(_))
}

fn as_real(value: &Value) -> f64 {
    match value {
        Value::Integer(value) => *value as f64,
        Value::Real(value) => *value,
        _ => unreachable!("numeric values are checked before conversion"),
    }
}

pub(super) fn checked_real(value: f64, expression: &Expression) -> Result<Value, Diagnostic> {
    if value.is_finite() {
        Ok(Value::Real(value))
    } else {
        Err(runtime_error(
            expression,
            "resultado real inválido ou fora do limite",
        ))
    }
}
