#[macro_export]
macro_rules! ignore_fill_input {
    ($evt:expr) => {{
        let ParseEvent::Json(event) = $evt else {
            return Ok(std::task::Poll::Pending);
        };
        event
    }};
}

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
    ($writer:expr, $parser:expr, $evt:expr, $f_type:ty) => {{
        match $evt {
            JsonEvent::ValueFloat | JsonEvent::ValueInt => {
                let number = $parser.current_float().map_err(json_parse_error)? as $f_type;
                $writer
                    .fp_number_value(number)
                    .await
                    .map_err(json_parse_error)?;
            }
            _ => {
                return Err(json_parse_error(format!(
                    "error: expect float, got `{:?}`",
                    $evt
                )));
            }
        }
    }};
}

#[macro_export]
macro_rules! string_value {
    ($writer:expr, $string:expr) => {{
        $writer.start_string_value_writer().await?;
        $writer
            .write_string_value_writer($string.as_bytes())
            .await?;
        $writer.finish_string_value_writer().await?;
    }};
}

#[macro_export]
macro_rules! string {
    ($writer:expr, $parser:expr, $evt:expr) => {{
        expect_event!($evt, JsonEvent::ValueString);
        let string = $parser.current_str().map_err(json_parse_error)?;
        $writer.start_string_value_writer().await?;
        $writer.write_string_value_writer(string.as_bytes()).await?;
        $writer.finish_string_value_writer().await?;
        string
    }};
}

#[macro_export]
macro_rules! bool_value {
    ($writer:expr, $parser:expr, $evt:expr) => {{
        match $evt {
            JsonEvent::ValueTrue => {
                $writer.bool_value(true).await.map_err(json_parse_error)?;
                true
            }
            JsonEvent::ValueFalse => {
                $writer.bool_value(false).await.map_err(json_parse_error)?;
                false
            }
            _ => {
                return Err(json_parse_error(format!(
                    "error: expecting {:?}, got `{:?}`",
                    "boolean", $evt
                )));
            }
        }
    }};
}
