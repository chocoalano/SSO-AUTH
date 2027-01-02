//! The second line of defence for what support staff type. The first is what the database lets the
//! support roles do; this guard only turns away, early and in plain words, what the roles would
//! refuse or what should never be tried.
//!
//! It reads the statement with a SQL parser and decides on what it means, never on how it is
//! spelled: a forbidden function hidden by letter case, a comment, a quoted name or a string that
//! only holds the word is told apart. What it lets through is what it passes on, written back from
//! the parsed form, so that any difference between how the parser and the database read the text
//! cannot carry anything along.

use std::ops::ControlFlow;

use sqlparser::ast::{
    Assignment, AssignmentTarget, DescribeAlias, Expr, FromTable, Insert, ObjectName, ObjectNamePart, Query, Select,
    SetExpr, Statement, TableFactor, TableObject, TableWithJoins, Value, ValueWithSpan,
};
use sqlparser::ast::{Visit, Visitor};
use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::parser::Parser;
use sqlparser::tokenizer::{Token, Tokenizer};

use super::classification::{WRITABLE, WritableSpec, open_columns};
use crate::models::ChangeKind;

/// The longest statement, in characters.
pub const MAX_LENGTH: usize = 8_000;

/// The functions a read may call. Everything else is turned away, which keeps out what reads files,
/// sleeps, takes locks, changes settings, reaches other servers or ends sessions, and what is added
/// to PostgreSQL later. Length-multiplying ones (`repeat`, `lpad`) and row-multiplying ones
/// (`generate_series`) are left out because the statement timeout is the only thing that would stop them;
/// so is `WITH RECURSIVE`, which makes rows without end in the same way.
const FUNCTIONS: &[&str] = &[
    // Aggregates
    "count",
    "sum",
    "avg",
    "min",
    "max",
    "bool_and",
    "bool_or",
    "every",
    "string_agg",
    "array_agg",
    "json_agg",
    "jsonb_agg",
    "stddev",
    "stddev_pop",
    "stddev_samp",
    "variance",
    "var_pop",
    "var_samp",
    "percentile_cont",
    "percentile_disc",
    "mode",
    // Window
    "row_number",
    "rank",
    "dense_rank",
    "percent_rank",
    "cume_dist",
    "ntile",
    "lag",
    "lead",
    "first_value",
    "last_value",
    "nth_value",
    // Text
    "lower",
    "upper",
    "initcap",
    "length",
    "char_length",
    "character_length",
    "octet_length",
    "substr",
    "substring",
    "left",
    "right",
    "btrim",
    "ltrim",
    "rtrim",
    "trim",
    "replace",
    "concat",
    "concat_ws",
    "split_part",
    "strpos",
    "position",
    "starts_with",
    "reverse",
    // Numbers
    "abs",
    "ceil",
    "ceiling",
    "floor",
    "round",
    "trunc",
    "mod",
    "power",
    "sqrt",
    "sign",
    "greatest",
    "least",
    // Nulls
    "coalesce",
    "nullif",
    // Time
    "now",
    "current_date",
    "current_time",
    "current_timestamp",
    "localtime",
    "localtimestamp",
    "date_trunc",
    "date_part",
    "extract",
    "age",
    "make_date",
    "to_char",
    "to_date",
    "to_timestamp",
    // Structures
    "json_typeof",
    "jsonb_typeof",
    "json_array_length",
    "jsonb_array_length",
    "array_length",
    "cardinality",
];

/// The options of `EXPLAIN` that only describe the plan. The others, `ANALYZE` above all, run it.
const EXPLAIN_OPTIONS: &[&str] = &["verbose", "costs", "format", "settings", "generic_plan"];

const NOT_ALLOWED_FUNCTION: &str = "Fungsi itu tidak ada di daftar yang diizinkan untuk sesi baca.";
const NOT_ALLOWED_SOURCE: &str = "Di FROM hanya tabel, subkueri, dan gabungan yang boleh dipakai, bukan fungsi tabel.";
const NOT_ALLOWED_LOCK: &str = "Penguncian baris (FOR UPDATE, FOR SHARE) tidak boleh dipakai di sesi baca.";
const NOT_ALLOWED_INTO: &str = "SELECT INTO membuat tabel dan tidak boleh dipakai di sesi baca.";
const NOT_ALLOWED_CHANGE: &str = "Pernyataan yang mengubah data tidak boleh ada di dalam kueri baca.";
const NOT_ALLOWED_ANALYZE: &str = "EXPLAIN hanya boleh tanpa ANALYZE dan tanpa opsi yang menjalankan kueri.";
const NOT_ALLOWED_RECURSIVE: &str =
    "WITH RECURSIVE tidak boleh dipakai di sesi baca, karena bisa membuat baris tanpa henti. Pakai WITH biasa.";
const NOT_ALLOWED_ESCAPE: &str = "Nama bergaya U&\"...\" tidak boleh dipakai, karena bisa menyembunyikan nama fungsi.";

/// Why a statement was turned down. None of the reasons quotes the statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    MoreThanOne,
    NotARead,
    /// Something a read must not contain; the text says what, in words.
    Forbidden(&'static str),
    TooLong,
    /// What is not a whole PostgreSQL statement, or too deeply nested to read.
    Unreadable,
    /// Not an `INSERT ... VALUES`, `UPDATE` or `DELETE` of one table.
    NotAWrite,
    /// An `UPDATE` or a `DELETE` that does not say which rows.
    NoWhere,
    /// Something besides the one table: a join, `FROM`, `USING`, an alias.
    MoreThanOneTable,
    ColumnNotWritable,
    TableNotWritable,
}

impl Refusal {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Empty => "Tulis pernyataan SQL dulu.",
            Self::MoreThanOne => "Hanya satu pernyataan yang boleh dikirim sekali jalan.",
            Self::NotARead => {
                "Sesi ini hanya boleh membaca: SELECT, WITH ... SELECT, VALUES, atau EXPLAIN tanpa ANALYZE."
            }
            Self::TooLong => "Pernyataan terlalu panjang. Batasnya 8.000 karakter.",
            Self::Unreadable => "Pernyataan tidak bisa dibaca sebagai satu pernyataan SQL PostgreSQL yang utuh.",
            Self::NotAWrite => {
                "Usul perubahan hanya boleh INSERT ... VALUES, UPDATE ... WHERE, atau DELETE ... WHERE pada satu tabel."
            }
            Self::NoWhere => "UPDATE dan DELETE harus punya WHERE yang menyebut baris mana.",
            Self::MoreThanOneTable => "Hanya satu tabel yang boleh disebut, tanpa JOIN, FROM, USING, atau alias.",
            Self::ColumnNotWritable => "Kolom itu tidak boleh diisi atau diubah lewat usul perubahan.",
            Self::TableNotWritable => "Tabel itu tidak boleh diubah lewat usul perubahan.",
            Self::Forbidden(reason) => reason,
        }
    }
}

/// A statement the guard let through, as it is passed on: written back from its parsed form, with
/// no comments and no closing semicolon.
#[derive(Debug, PartialEq, Eq)]
pub enum Accepted {
    Read(String),
    /// `EXPLAIN` without `ANALYZE`, which shows a plan and runs nothing.
    Explain(String),
}

impl Accepted {
    pub fn sql(&self) -> &str {
        match self {
            Self::Read(sql) | Self::Explain(sql) => sql,
        }
    }
}

pub fn check(sql: &str) -> Result<(), Refusal> {
    accept(sql).map(|_| ())
}

pub fn accept(sql: &str) -> Result<Accepted, Refusal> {
    if sql.trim().is_empty() {
        return Err(Refusal::Empty);
    }
    if sql.chars().count() > MAX_LENGTH {
        return Err(Refusal::TooLong);
    }
    if sql.contains('\0') {
        return Err(Refusal::Unreadable);
    }
    reject_escaped_names(sql)?;

    let mut statements = Parser::parse_sql(&PostgreSqlDialect {}, sql).map_err(|_| Refusal::Unreadable)?;
    let statement = match statements.len() {
        0 => return Err(Refusal::Empty),
        1 => statements.remove(0),
        _ => return Err(Refusal::MoreThanOne),
    };
    let accepted = judge(&statement)?;

    // What is passed on must read back as exactly what was judged.
    let again = Parser::parse_sql(&PostgreSqlDialect {}, accepted.sql()).map_err(|_| Refusal::Unreadable)?;
    if again != [statement] {
        return Err(Refusal::Unreadable);
    }

    Ok(accepted)
}

fn judge(statement: &Statement) -> Result<Accepted, Refusal> {
    match statement {
        Statement::Query(query) => {
            check_query(query)?;

            Ok(Accepted::Read(query.to_string()))
        }
        Statement::Explain {
            describe_alias: DescribeAlias::Explain,
            analyze: false,
            query_plan: false,
            estimate: false,
            statement: inner,
            options,
            ..
        } => {
            let described_only = options.iter().flatten().all(|option| {
                option.name.quote_style.is_none()
                    && EXPLAIN_OPTIONS.contains(&option.name.value.to_lowercase().as_str())
            });
            if !described_only {
                return Err(Refusal::Forbidden(NOT_ALLOWED_ANALYZE));
            }
            let Statement::Query(query) = inner.as_ref() else {
                return Err(Refusal::NotARead);
            };
            check_query(query)?;

            Ok(Accepted::Explain(statement.to_string()))
        }
        Statement::Explain { analyze: true, .. } => Err(Refusal::Forbidden(NOT_ALLOWED_ANALYZE)),
        _ => Err(Refusal::NotARead),
    }
}

fn check_query(query: &Query) -> Result<(), Refusal> {
    match query.visit(&mut Reading) {
        ControlFlow::Break(refusal) => Err(refusal),
        ControlFlow::Continue(()) => Ok(()),
    }
}

/// A name written `U&"..."` can spell a function that no word check would find. The parser reads it
/// as something else, so it is looked for in the words themselves.
fn reject_escaped_names(sql: &str) -> Result<(), Refusal> {
    let tokens = Tokenizer::new(&PostgreSqlDialect {}, sql)
        .tokenize()
        .map_err(|_| Refusal::Unreadable)?;

    for window in tokens.windows(3) {
        if let [Token::Word(prefix), Token::Ampersand, Token::Word(name)] = window
            && prefix.quote_style.is_none()
            && prefix.value.eq_ignore_ascii_case("u")
            && name.quote_style == Some('"')
        {
            return Err(Refusal::Forbidden(NOT_ALLOWED_ESCAPE));
        }
    }

    Ok(())
}

/// Walks everything inside a query, every subquery, expression and source in it, and stops at the
/// first thing a read may not hold. The walk is the parser's own, so no corner of the tree is
/// skipped by the guard's own recursion.
struct Reading;

impl Visitor for Reading {
    type Break = Refusal;

    fn pre_visit_query(&mut self, query: &Query) -> ControlFlow<Refusal> {
        if !query.locks.is_empty() {
            return ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_LOCK));
        }
        if changes_data(&query.body) {
            return ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_CHANGE));
        }
        if query.with.as_ref().is_some_and(|with| with.recursive) {
            return ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_RECURSIVE));
        }

        ControlFlow::Continue(())
    }

    fn pre_visit_select(&mut self, select: &Select) -> ControlFlow<Refusal> {
        if select.into.is_some() {
            return ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_INTO));
        }

        ControlFlow::Continue(())
    }

    // A statement inside a query is a data-changing CTE, and only that.
    fn pre_visit_statement(&mut self, _statement: &Statement) -> ControlFlow<Refusal> {
        ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_CHANGE))
    }

    fn pre_visit_table_factor(&mut self, factor: &TableFactor) -> ControlFlow<Refusal> {
        match factor {
            TableFactor::Table { args: None, .. } | TableFactor::Derived { .. } | TableFactor::NestedJoin { .. } => {
                ControlFlow::Continue(())
            }
            _ => ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_SOURCE)),
        }
    }

    fn pre_visit_expr(&mut self, expr: &Expr) -> ControlFlow<Refusal> {
        match expr {
            Expr::Function(function) if !allowed(&function.name) || function.uses_odbc_syntax => {
                ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_FUNCTION))
            }
            _ => ControlFlow::Continue(()),
        }
    }
}

fn changes_data(body: &SetExpr) -> bool {
    match body {
        SetExpr::Insert(_) | SetExpr::Update(_) | SetExpr::Delete(_) | SetExpr::Merge(_) => true,
        SetExpr::SetOperation { left, right, .. } => changes_data(left) || changes_data(right),
        _ => false,
    }
}

/// Whether a call names one of the allowed functions and nothing qualified or computed. A quoted
/// name is taken as it is spelled, since quoting makes PostgreSQL do the same.
fn allowed(name: &ObjectName) -> bool {
    let [ObjectNamePart::Identifier(ident)] = name.0.as_slice() else {
        return false;
    };
    let spelled = if ident.quote_style.is_some() {
        ident.value.clone()
    } else {
        ident.value.to_lowercase()
    };

    FUNCTIONS.contains(&spelled.as_str())
}

const NOT_ALLOWED_RETURNING: &str = "RETURNING tidak perlu ditulis; platform menambahkannya sendiri.";
const NOT_ALLOWED_QUERY: &str = "Subkueri, CTE, dan SELECT tidak boleh dipakai di dalam usul perubahan.";
const NOT_ALLOWED_TIME: &str = "Fungsi waktu (now, current_date, dan sejenisnya) tidak dipakai di usul perubahan, karena jawabannya beda tiap dijalankan. Tulis tanggal dan jamnya langsung.";
const NOT_ALLOWED_PLACEHOLDER: &str = "Nilai harus ditulis langsung, bukan sebagai parameter.";

/// The schema whose tables a change may reach.
const SCHEMA: &str = "hrms";

/// A change the guard let through, as it is passed on: written back from the parsed form, naming
/// the table and its columns in one way however they were spelled.
#[derive(Debug, PartialEq, Eq)]
pub struct WritePlan {
    pub kind: ChangeKind,
    pub table: String,
    /// The change itself, reporting `id` and the open columns of every row it touches.
    pub run_sql: String,
    /// The rows the change is about, as they are before it. An insert has none.
    pub before_sql: Option<String>,
}

pub fn accept_write(sql: &str) -> Result<WritePlan, Refusal> {
    accept_write_in(sql, WRITABLE)
}

/// Judges a change against a given list of what may be written, which is how the rules for what
/// the real list does not yet allow are tried.
pub fn accept_write_in(sql: &str, writable: &[WritableSpec]) -> Result<WritePlan, Refusal> {
    if sql.trim().is_empty() {
        return Err(Refusal::Empty);
    }
    if sql.chars().count() > MAX_LENGTH {
        return Err(Refusal::TooLong);
    }
    if sql.contains('\0') {
        return Err(Refusal::Unreadable);
    }
    reject_escaped_names(sql)?;

    let mut statements = Parser::parse_sql(&PostgreSqlDialect {}, sql).map_err(|_| Refusal::Unreadable)?;
    let statement = match statements.len() {
        0 => return Err(Refusal::Empty),
        1 => statements.remove(0),
        _ => return Err(Refusal::MoreThanOne),
    };

    match &statement {
        Statement::Update(update) => {
            let table = table_of(&update.table, writable)?;
            if !update.table.joins.is_empty() || update.from.is_some() {
                return Err(Refusal::MoreThanOneTable);
            }
            let selection = update.selection.as_ref().ok_or(Refusal::NoWhere)?;
            let columns = named_columns(&update.assignments, table)?;
            if update.returning.is_some() {
                return Err(Refusal::Forbidden(NOT_ALLOWED_RETURNING));
            }
            for assignment in &update.assignments {
                writing(&assignment.value)?;
            }
            writing(selection)?;

            let sets = columns
                .iter()
                .zip(&update.assignments)
                .map(|(column, assignment)| format!(r#""{column}" = {}"#, assignment.value))
                .collect::<Vec<_>>()
                .join(", ");
            let run = format!(
                r#"UPDATE {SCHEMA}."{}" SET {sets} WHERE {selection} RETURNING {}"#,
                table.table,
                returning(table)?
            );
            let rebuilt = reread(&run)?;
            let Statement::Update(rebuilt_update) = &rebuilt else {
                return Err(Refusal::Unreadable);
            };
            let mut judged = update.clone();
            same_bare_table(&judged.table, &rebuilt_update.table)?;
            judged.table = rebuilt_update.table.clone();
            same_assignments(&judged.assignments, &rebuilt_update.assignments)?;
            judged.assignments = rebuilt_update.assignments.clone();
            judged.returning = rebuilt_update.returning.clone();
            if Statement::Update(judged) != rebuilt {
                return Err(Refusal::NotAWrite);
            }

            plan(ChangeKind::Update, table, run, Some(selection))
        }
        Statement::Delete(delete) => {
            let FromTable::WithFromKeyword(from) = &delete.from else {
                return Err(Refusal::NotAWrite);
            };
            let [from] = from.as_slice() else {
                return Err(Refusal::MoreThanOneTable);
            };
            let table = table_of(from, writable)?;
            if !table.delete {
                return Err(Refusal::TableNotWritable);
            }
            if !from.joins.is_empty() || delete.using.is_some() || !delete.tables.is_empty() {
                return Err(Refusal::MoreThanOneTable);
            }
            let selection = delete.selection.as_ref().ok_or(Refusal::NoWhere)?;
            if delete.returning.is_some() {
                return Err(Refusal::Forbidden(NOT_ALLOWED_RETURNING));
            }
            writing(selection)?;

            let run = format!(
                r#"DELETE FROM {SCHEMA}."{}" WHERE {selection} RETURNING {}"#,
                table.table,
                returning(table)?
            );
            let rebuilt = reread(&run)?;
            let Statement::Delete(rebuilt_delete) = &rebuilt else {
                return Err(Refusal::Unreadable);
            };
            let FromTable::WithFromKeyword(rebuilt_from) = &rebuilt_delete.from else {
                return Err(Refusal::Unreadable);
            };
            same_bare_table(from, &rebuilt_from[0])?;
            let mut judged = delete.clone();
            judged.from = rebuilt_delete.from.clone();
            judged.returning = rebuilt_delete.returning.clone();
            if Statement::Delete(judged) != rebuilt {
                return Err(Refusal::NotAWrite);
            }

            plan(ChangeKind::Delete, table, run, Some(selection))
        }
        Statement::Insert(insert) => {
            let TableObject::TableName(name) = &insert.table else {
                return Err(Refusal::NotAWrite);
            };
            let table = writable_table(name, writable)?;
            if table.insert_columns.is_empty() {
                return Err(Refusal::TableNotWritable);
            }
            if insert.returning.is_some() {
                return Err(Refusal::Forbidden(NOT_ALLOWED_RETURNING));
            }
            let columns = insert_columns(insert, table)?;
            let rows = values_of(insert, columns.len())?;
            for row in &rows {
                for value in *row {
                    writing(value)?;
                }
            }

            let listed = columns
                .iter()
                .map(|column| format!(r#""{column}""#))
                .collect::<Vec<_>>()
                .join(", ");
            let values = rows
                .iter()
                .map(|row| format!("({})", row.iter().map(Expr::to_string).collect::<Vec<_>>().join(", ")))
                .collect::<Vec<_>>()
                .join(", ");
            let run = format!(
                r#"INSERT INTO {SCHEMA}."{}" ({listed}) VALUES {values} RETURNING {}"#,
                table.table,
                returning(table)?
            );
            let rebuilt = reread(&run)?;
            let Statement::Insert(rebuilt_insert) = &rebuilt else {
                return Err(Refusal::Unreadable);
            };
            let mut judged = insert.clone();
            judged.table = rebuilt_insert.table.clone();
            judged.columns = rebuilt_insert.columns.clone();
            judged.returning = rebuilt_insert.returning.clone();
            if Statement::Insert(judged) != rebuilt {
                return Err(Refusal::NotAWrite);
            }

            plan(ChangeKind::Insert, table, run, None)
        }
        _ => Err(Refusal::NotAWrite),
    }
}

fn plan(
    kind: ChangeKind,
    table: &WritableSpec,
    run_sql: String,
    selection: Option<&Expr>,
) -> Result<WritePlan, Refusal> {
    let before_sql = match selection {
        Some(selection) => {
            let before = format!(
                r#"SELECT {} FROM {SCHEMA}."{}" WHERE {selection} ORDER BY "id""#,
                returning(table)?,
                table.table
            );
            // What is run to see the rows is read back like what is run to change them.
            let again = reread(&before)?;
            let Statement::Query(query) = &again else {
                return Err(Refusal::Unreadable);
            };
            check_query(query)?;
            let SetExpr::Select(select) = query.body.as_ref() else {
                return Err(Refusal::Unreadable);
            };
            if select.selection.as_ref() != Some(selection) {
                return Err(Refusal::Unreadable);
            }

            Some(before)
        }
        None => None,
    };

    Ok(WritePlan {
        kind,
        table: table.table.to_owned(),
        run_sql,
        before_sql,
    })
}

/// What a statement is read back as, which must be one statement and nothing else.
fn reread(sql: &str) -> Result<Statement, Refusal> {
    let mut statements = Parser::parse_sql(&PostgreSqlDialect {}, sql).map_err(|_| Refusal::Unreadable)?;

    match statements.len() {
        1 => Ok(statements.remove(0)),
        _ => Err(Refusal::Unreadable),
    }
}

/// `id` and the open columns, as the list `RETURNING` and `SELECT` give.
fn returning(table: &WritableSpec) -> Result<String, Refusal> {
    let columns = open_columns(table.table).ok_or(Refusal::TableNotWritable)?;

    Ok(columns
        .iter()
        .map(|column| format!(r#""{column}""#))
        .collect::<Vec<_>>()
        .join(", "))
}

fn table_of<'a>(source: &TableWithJoins, writable: &'a [WritableSpec]) -> Result<&'a WritableSpec, Refusal> {
    let TableFactor::Table { name, .. } = &source.relation else {
        return Err(Refusal::MoreThanOneTable);
    };

    writable_table(name, writable)
}

/// The table a name stands for, if it is `hrms.<table>` or `<table>` of the list. Quoting keeps the
/// letter case of a name, and not quoting folds it, as PostgreSQL does.
fn writable_table<'a>(name: &ObjectName, writable: &'a [WritableSpec]) -> Result<&'a WritableSpec, Refusal> {
    let spelled: Vec<String> = name
        .0
        .iter()
        .map(|part| match part {
            ObjectNamePart::Identifier(ident) => Some(folded(ident)),
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or(Refusal::TableNotWritable)?;
    let table = match spelled.as_slice() {
        [table] => table,
        [schema, table] if schema == SCHEMA => table,
        _ => return Err(Refusal::TableNotWritable),
    };

    writable
        .iter()
        .find(|spec| spec.table == table && open_columns(spec.table).is_some())
        .ok_or(Refusal::TableNotWritable)
}

fn folded(ident: &sqlparser::ast::Ident) -> String {
    if ident.quote_style.is_some() {
        ident.value.clone()
    } else {
        ident.value.to_lowercase()
    }
}

/// The columns an `UPDATE` sets, each of them one of the table's own that the list names.
fn named_columns(assignments: &[Assignment], table: &WritableSpec) -> Result<Vec<String>, Refusal> {
    let mut columns: Vec<String> = Vec::new();

    for assignment in assignments {
        let AssignmentTarget::ColumnName(name) = &assignment.target else {
            return Err(Refusal::ColumnNotWritable);
        };
        let [ObjectNamePart::Identifier(ident)] = name.0.as_slice() else {
            return Err(Refusal::ColumnNotWritable);
        };
        let column = folded(ident);
        if !table.update_columns.contains(&column.as_str()) || columns.contains(&column) {
            return Err(Refusal::ColumnNotWritable);
        }
        columns.push(column);
    }
    if columns.is_empty() {
        return Err(Refusal::NotAWrite);
    }

    Ok(columns)
}

/// The columns an `INSERT` names: the ones the list allows for a new row, each once.
fn insert_columns(insert: &Insert, table: &WritableSpec) -> Result<Vec<String>, Refusal> {
    let mut columns: Vec<String> = Vec::new();

    for name in &insert.columns {
        let [ObjectNamePart::Identifier(ident)] = name.0.as_slice() else {
            return Err(Refusal::ColumnNotWritable);
        };
        let column = folded(ident);
        if column == "id" || !table.insert_columns.contains(&column.as_str()) || columns.contains(&column) {
            return Err(Refusal::ColumnNotWritable);
        }
        columns.push(column);
    }
    if columns.is_empty() {
        return Err(Refusal::NotAWrite);
    }

    Ok(columns)
}

/// The rows of `INSERT ... VALUES`, each as long as the list of columns.
fn values_of(insert: &Insert, width: usize) -> Result<Vec<&Vec<Expr>>, Refusal> {
    let Some(source) = insert.source.as_deref() else {
        return Err(Refusal::NotAWrite);
    };
    let SetExpr::Values(values) = source.body.as_ref() else {
        return Err(Refusal::NotAWrite);
    };
    let rows: Vec<&Vec<Expr>> = values.rows.iter().map(|row| &row.content).collect();
    if rows.is_empty() || rows.iter().any(|row| row.len() != width) {
        return Err(Refusal::NotAWrite);
    }

    Ok(rows)
}

/// The table as it stands, bare: nothing but a name, so no alias, hint, `ONLY` or sample hangs on it.
fn same_bare_table(judged: &TableWithJoins, rebuilt: &TableWithJoins) -> Result<(), Refusal> {
    let (TableFactor::Table { .. }, TableFactor::Table { name, .. }) = (&judged.relation, &rebuilt.relation) else {
        return Err(Refusal::MoreThanOneTable);
    };
    let mut bare = judged.clone();
    if let TableFactor::Table { name: judged_name, .. } = &mut bare.relation {
        *judged_name = name.clone();
    }

    if &bare == rebuilt {
        Ok(())
    } else {
        Err(Refusal::MoreThanOneTable)
    }
}

/// Each value is what was read, only that its target is now spelled the one way.
fn same_assignments(judged: &[Assignment], rebuilt: &[Assignment]) -> Result<(), Refusal> {
    if judged.len() == rebuilt.len()
        && judged
            .iter()
            .zip(rebuilt)
            .all(|(judged, rebuilt)| judged.value == rebuilt.value)
    {
        Ok(())
    } else {
        Err(Refusal::Unreadable)
    }
}

/// An expression of a change: what a read may hold, and no query at all.
fn writing(expr: &Expr) -> Result<(), Refusal> {
    match expr.visit(&mut Writing) {
        ControlFlow::Break(refusal) => Err(refusal),
        ControlFlow::Continue(()) => Ok(()),
    }
}

struct Writing;

impl Visitor for Writing {
    type Break = Refusal;

    fn pre_visit_query(&mut self, _query: &Query) -> ControlFlow<Refusal> {
        ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_QUERY))
    }

    fn pre_visit_statement(&mut self, _statement: &Statement) -> ControlFlow<Refusal> {
        ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_QUERY))
    }

    fn pre_visit_value(&mut self, value: &ValueWithSpan) -> ControlFlow<Refusal> {
        match value.value {
            Value::Placeholder(_) => ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_PLACEHOLDER)),
            _ => ControlFlow::Continue(()),
        }
    }

    fn pre_visit_expr(&mut self, expr: &Expr) -> ControlFlow<Refusal> {
        match expr {
            Expr::Function(function) if !allowed(&function.name) || function.uses_odbc_syntax => {
                ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_FUNCTION))
            }
            Expr::Function(function) if depends_on_time(&function.name) => {
                ControlFlow::Break(Refusal::Forbidden(NOT_ALLOWED_TIME))
            }
            _ => ControlFlow::Continue(()),
        }
    }
}

/// The functions that answer by the moment they run, which a preview and its execution would
/// answer differently.
const TIME_DEPENDENT: &[&str] = &[
    "now",
    "current_date",
    "current_time",
    "current_timestamp",
    "localtime",
    "localtimestamp",
    "age",
];

fn depends_on_time(name: &ObjectName) -> bool {
    matches!(name.0.as_slice(), [ObjectNamePart::Identifier(ident)] if TIME_DEPENDENT.contains(&ident.value.to_lowercase().as_str()))
}
