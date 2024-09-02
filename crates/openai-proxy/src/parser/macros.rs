#[macro_export]
macro_rules! expect_event {
    ($evt:expr, $expected:pat) => {{
        if !matches!($evt, $expected) {
            return Err(json_parse_error(format!(
                "error: expect `{:?}`, got `{:?}`",
                stringify!($expected),
                $evt
            )));
        }
    }};
}

#[macro_export]
macro_rules! nullable {
    ($evt:expr, $before_ret:block) => {{
        if matches!($evt, JsonEvent::ValueNull) {
            $before_ret
            return Ok(std::task::Poll::Ready(()));
        }
    }};
}

#[macro_export]
macro_rules! int {
    ($writer:expr, $parser:expr, $evt:expr, $int_type:ty) => {{
        expect_event!($evt, JsonEvent::ValueInt);
        let number: $int_type = $parser.current_int().map_err(json_parse_error)?;
        $writer.number_value(number).await?;
    }};
}

#[macro_export]
macro_rules! float {
    ($writer:expr, $parser:expr, $evt:expr, $int_type:ty) => {{
        expect_event!($evt, JsonEvent::ValueFloat);
        let number = $parser.current_float().map_err(json_parse_error)? as $int_type;
        $writer
            .fp_number_value(number)
            .await
            .map_err(json_parse_error)?;
    }};
}

#[macro_export]
macro_rules! string {
    ($writer:expr, $parser:expr, $evt:expr) => {{
        expect_event!($evt, JsonEvent::ValueString);
        let string = $parser.current_str().map_err(json_parse_error)?;
        $writer
            .string_value(string)
            .await
            .map_err(json_parse_error)?;
    }};
}

#[macro_export]
macro_rules! bool_value {
    ($writer:expr, $parser:expr, $evt:expr) => {{
        match $evt {
            JsonEvent::ValueTrue => $writer.bool_value(true).await.map_err(json_parse_error)?,
            JsonEvent::ValueFalse => $writer.bool_value(false).await.map_err(json_parse_error)?,
            _ => {
                return Err(json_parse_error(format!(
                    "error: expecting {:?}, got `{:?}`",
                    "boolean", $evt
                )));
            }
        }
    }};
}
