//! Saves that are SQLite databases. Windows has the library itself, and the
//! app links that one already; elsewhere it is built in.

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::Path;
use std::ptr::{null, null_mut};

#[cfg(not(windows))]
use libsqlite3_sys as _;

use crate::facts::Fact;

const OK: c_int = 0;
const ROW: c_int = 100;
const INTEGER: c_int = 1;
const FLOAT: c_int = 2;
const TEXT: c_int = 3;
const READ_ONLY: c_int = 1;

#[cfg_attr(windows, link(name = "winsqlite3"))]
unsafe extern "C" {
    fn sqlite3_open_v2(
        filename: *const c_char,
        database: *mut *mut c_void,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_prepare_v2(
        database: *mut c_void,
        sql: *const c_char,
        bytes: c_int,
        statement: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(statement: *mut c_void) -> c_int;
    fn sqlite3_column_count(statement: *mut c_void) -> c_int;
    fn sqlite3_column_name(statement: *mut c_void, column: c_int) -> *const c_char;
    fn sqlite3_column_type(statement: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_column_double(statement: *mut c_void, column: c_int) -> c_double;
    fn sqlite3_column_text(statement: *mut c_void, column: c_int) -> *const u8;
    fn sqlite3_column_bytes(statement: *mut c_void, column: c_int) -> c_int;
    fn sqlite3_finalize(statement: *mut c_void) -> c_int;
    fn sqlite3_close(database: *mut c_void) -> c_int;
}

pub struct Database(*mut c_void);

impl Drop for Database {
    fn drop(&mut self) {
        // SAFETY: opened by `open`, closed only here
        unsafe { sqlite3_close(self.0) };
    }
}

struct Statement(*mut c_void);

impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: made by `rows`, finalized only here, before its database
        unsafe { sqlite3_finalize(self.0) };
    }
}

impl Database {
    pub fn open(file: &Path) -> Option<Database> {
        Self::open_as(file, READ_ONLY)
    }

    fn open_as(file: &Path, flags: c_int) -> Option<Database> {
        let name = CString::new(file.to_string_lossy().as_bytes()).ok()?;
        let mut handle = null_mut();
        // SAFETY: both pointers live through the call; also a failed one
        // gives a handle that has to be closed
        let opened = unsafe { sqlite3_open_v2(name.as_ptr(), &raw mut handle, flags, null()) };
        let database = Database(handle);
        (opened == OK).then_some(database)
    }

    /// Every row of an answer, as (column, value). `None`: it has no answer.
    pub fn rows(&self, ask: &str) -> Option<Vec<Vec<(String, Fact)>>> {
        let ask = CString::new(ask).ok()?;
        let mut handle = null_mut();
        // SAFETY: the database is open and the text ends in a zero
        let made =
            unsafe { sqlite3_prepare_v2(self.0, ask.as_ptr(), -1, &raw mut handle, null_mut()) };
        let statement = Statement(handle);
        if made != OK {
            return None;
        }
        let mut out = Vec::new();
        // SAFETY: the statement is alive; columns are below its count, and
        // what they point to is copied before the next step
        unsafe {
            let columns = sqlite3_column_count(statement.0);
            while sqlite3_step(statement.0) == ROW {
                let mut row = Vec::new();
                for at in 0..columns {
                    let fact = match sqlite3_column_type(statement.0, at) {
                        INTEGER | FLOAT => Fact::Number(sqlite3_column_double(statement.0, at)),
                        TEXT => {
                            let text = sqlite3_column_text(statement.0, at);
                            let size = sqlite3_column_bytes(statement.0, at);
                            if text.is_null() {
                                continue;
                            }
                            let bytes =
                                std::slice::from_raw_parts(text, usize::try_from(size).ok()?);
                            Fact::Text(String::from_utf8_lossy(bytes).into_owned())
                        }
                        _ => continue,
                    };
                    let name = sqlite3_column_name(statement.0, at);
                    if name.is_null() {
                        continue;
                    }
                    row.push((CStr::from_ptr(name).to_string_lossy().into_owned(), fact));
                }
                out.push(row);
            }
        }
        Some(out)
    }
}

#[cfg(test)]
pub(crate) fn make(file: &Path, asks: &[&str]) {
    // to write, and made when it isn't there
    let base = Database::open_as(file, 2 | 4).unwrap();
    for ask in asks {
        base.rows(ask).unwrap();
    }
}
