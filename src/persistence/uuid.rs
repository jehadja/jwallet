//! UUID binding follows the connection that will execute the actual query.
use crate::Error;
use laravel::db;
pub(crate) fn expression_on(value: db::Value<'static>, driver: db::Driver) -> db::Expr {
    if driver == db::Driver::Postgres {
        let mut sql = db::Raw::__template();
        sql.__sql("CAST(");
        sql.__value(value);
        sql.__sql(" AS UUID)");
        db::expr(sql)
    } else {
        db::expr(value)
    }
}
pub(crate) fn text_on(value: impl Into<String>, driver: db::Driver) -> Result<db::Expr, Error> {
    Ok(expression_on(
        db::Value::Text(Some(value.into().into())),
        driver,
    ))
}
