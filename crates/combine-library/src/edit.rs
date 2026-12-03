//! 0.0.2 item 1, step A: field edits. One transaction per call, `rev` from `BatchTx::next_rev`, an
//! optional `if_rev` guard, the values before the edit handed back so an undo is another edit. An
//! edit writes NO import_undo_row: it only bumps the song's `rev`, which is what keeps a song the
//! user edited out of an import undo. The music file is never touched (no path is opened here).

use super::api::*;
use super::*;
use rusqlite::types::Value;

impl Field {
    pub(crate) fn column(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Artist => "artist",
            Field::Album => "album",
            Field::Label => "label",
            Field::Genre => "genre",
            Field::Remixer => "remixer",
            Field::Producer => "producer",
            Field::Mix => "mix",
            Field::CatalogNo => "catalog_no",
            Field::ReleaseName => "release_name",
            Field::Lyrics => "lyrics",
            Field::Comment => "comment",
            Field::KeyText => "key_text",
            Field::TrackNo => "track_no",
            Field::ReleaseDate => "release_date",
            Field::Year => "year",
            Field::Rating => "rating",
            Field::Colour => "colour",
            Field::ColourRgb => "colour_rgb",
            Field::Comment2 => "comment2",
            Field::GainTrimDb => "gain_trim_db",
        }
    }

    /// A tag field: an edit is recorded in `edited_fields` and can be reverted to the file's value.
    pub fn is_tag(self) -> bool {
        !matches!(self, Field::Rating | Field::Colour | Field::ColourRgb | Field::Comment2 | Field::GainTrimDb)
    }

    fn is_int(self) -> bool {
        matches!(self, Field::TrackNo | Field::Year | Field::Rating | Field::Colour | Field::ColourRgb)
    }

    fn is_real(self) -> bool {
        matches!(self, Field::GainTrimDb)
    }

    /// NOT NULL columns: the value can be changed, never emptied.
    fn not_null(self) -> bool {
        matches!(self, Field::Rating | Field::Colour)
    }
}

fn to_sql(v: &FieldValue) -> Value {
    match v {
        FieldValue::Null => Value::Null,
        FieldValue::Int(i) => Value::Integer(*i),
        FieldValue::Real(f) => Value::Real(*f),
        FieldValue::Text(s) => Value::Text(s.clone()),
    }
}

fn from_sql(v: Value) -> FieldValue {
    match v {
        Value::Null => FieldValue::Null,
        Value::Integer(i) => FieldValue::Int(i),
        Value::Real(f) => FieldValue::Real(f),
        Value::Text(s) => FieldValue::Text(s),
        Value::Blob(_) => FieldValue::Null,
    }
}

fn check(e: &FieldEdit) -> Result<(), Refused> {
    let f = e.field;
    let bad = |m: &str| Err(refused(ErrorCode::Storage(m.to_string()), m));
    match (&e.value, f) {
        (FieldValue::Null, f) if f.not_null() => bad("That field cannot be empty."),
        (FieldValue::Null, _) => Ok(()),
        (FieldValue::Int(i), Field::Rating) if !(0..=5).contains(i) => bad("A rating is 0 to 5."),
        (FieldValue::Int(i), Field::Colour) if !(0..=7).contains(i) => bad("A colour is 0 to 7."),
        (FieldValue::Int(_), f) if f.is_int() => Ok(()),
        (FieldValue::Real(_), f) if f.is_real() => Ok(()),
        (FieldValue::Text(_), f) if !f.is_int() && !f.is_real() => Ok(()),
        _ => bad("That value does not fit that field."),
    }
}

/// `edited_fields` is a json list of field names: read and write it without a json crate (the
/// names are ours: letters and underscores only).
fn names_of(json: &str) -> Vec<String> {
    json.split('"').skip(1).step_by(2).map(str::to_string).collect()
}

fn names_json(names: &[String]) -> String {
    format!("[{}]", names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(","))
}

impl LibraryHandle {
    /// Edit fields of one song in ONE transaction and ONE UPDATE (so the search index is rewritten
    /// once). With `if_rev` the edit is refused with `Conflict{current_rev}` when the song changed
    /// since the caller read it. Setting a field to the value it has is a no-op (`count` 0).
    pub fn edit_fields(&self, role: Role, uid: Uid, if_rev: Option<i64>, edits: Vec<FieldEdit>) -> Result<EditSaved, Refused> {
        for e in &edits {
            check(e)?;
        }
        self.run_value(role, move |b| {
            let tx = b.tx();
            let (id, cur, ef): (i64, i64, String) = tx
                .query_row("SELECT id, rev, edited_fields FROM record WHERE uid = ?1", [&uid[..]], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()
                .map_err(storage)?
                .ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            if let Some(want) = if_rev {
                if want != cur {
                    return Err(refused(ErrorCode::Conflict { current_rev: cur }, "This song changed since you read it."));
                }
            }
            // the last edit of a field in the list wins
            let mut last: Vec<&FieldEdit> = Vec::new();
            for e in edits.iter().rev() {
                if !last.iter().any(|l| l.field == e.field) {
                    last.push(e);
                }
            }
            last.reverse();
            let mut previous = Vec::new();
            let mut changed: Vec<&FieldEdit> = Vec::new();
            for e in last {
                let old: Value = tx.query_row(&format!("SELECT {} FROM record WHERE id = ?1", e.field.column()), [id], |r| r.get(0)).map_err(storage)?;
                let old = from_sql(old);
                if old != e.value {
                    previous.push(FieldEdit { field: e.field, value: old });
                    changed.push(e);
                }
            }
            if changed.is_empty() {
                return Ok(EditSaved { saved: Saved { rev: cur, to: WriteTarget::Library, count: 0 }, previous });
            }
            let mut names = names_of(&ef);
            for e in &changed {
                let n = e.field.column().to_string();
                if e.field.is_tag() && !names.contains(&n) {
                    names.push(n);
                }
            }
            // the first edit of a tag keeps the value it had as the file value (`tags_read`), unless a tag scan already stored one:
            // that is what "put back to the file" returns to, with or without a scan
            for (e, old) in changed.iter().zip(previous.iter()) {
                if e.field.is_tag() {
                    let col = e.field.column();
                    tx.execute(
                        &format!("UPDATE record SET tags_read = json_set(coalesce(tags_read, '{{}}'), '$.{col}', ?1) WHERE id = ?2 AND json_type(coalesce(tags_read, '{{}}'), '$.{col}') IS NULL"),
                        rusqlite::params![to_sql(&old.value), id],
                    )
                    .map_err(storage)?;
                }
            }
            let rev = b.next_rev()?;
            let mut sets: Vec<String> = Vec::new();
            let mut vals: Vec<Value> = Vec::new();
            for e in &changed {
                vals.push(to_sql(&e.value));
                sets.push(format!("{} = ?{}", e.field.column(), vals.len()));
            }
            vals.push(Value::Text(names_json(&names)));
            sets.push(format!("edited_fields = ?{}", vals.len()));
            vals.push(Value::Integer(cs::now_ms()));
            sets.push(format!("modified_at = ?{}", vals.len()));
            vals.push(Value::Integer(rev));
            sets.push(format!("rev = ?{}", vals.len()));
            vals.push(Value::Integer(id));
            tx.execute(&format!("UPDATE record SET {} WHERE id = ?{}", sets.join(", "), vals.len()), rusqlite::params_from_iter(vals.iter())).map_err(storage)?;
            Ok(EditSaved { saved: Saved { rev, to: WriteTarget::Library, count: 1 }, previous })
        })
    }

    /// Put a tag field back to the value the file had (kept in `tags_read`) and drop it from
    /// `edited_fields`. Refused for a user-data field and when the file value is not known.
    pub fn revert_field(&self, role: Role, uid: Uid, field: Field) -> Result<Saved, Refused> {
        if !field.is_tag() {
            return Err(refused(ErrorCode::Storage("not a tag field".into()), "Only a tag field can be put back to the file value."));
        }
        self.run_value(role, move |b| {
            let tx = b.tx();
            let col = field.column();
            let (id, ef, from_file, kind): (i64, String, Option<String>, Option<String>) = tx
                .query_row(
                    &format!(
                        "SELECT id, edited_fields, CASE json_type(tags_read, '$.{col}') WHEN 'object' THEN json_extract(tags_read, '$.{col}.value') ELSE json_extract(tags_read, '$.{col}') END, json_type(tags_read, '$.{col}') FROM record WHERE uid = ?1"
                    ),
                    [&uid[..]],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .map_err(storage)?
                .ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            let mut names = names_of(&ef);
            if !names.contains(&col.to_string()) {
                return Err(refused(ErrorCode::NotFound, "That field has not been edited."));
            }
            // a stored empty value (the field was empty before the first edit) puts the field back to empty
            let empty = from_file.is_none() && kind.as_deref() == Some("null");
            let Some(v) = from_file.or_else(|| empty.then(String::new)) else { return Err(refused(ErrorCode::NotFound, "The file value is not known.")) };
            names.retain(|n| n != col);
            let value: Value = if empty {
                Value::Null
            } else if field.is_int() {
                v.trim().parse::<i64>().map(Value::Integer).map_err(|_| refused(ErrorCode::NotFound, "The file value is not a number."))?
            } else {
                Value::Text(v)
            };
            let rev = b.next_rev()?;
            tx.execute(&format!("UPDATE record SET {col} = ?1, edited_fields = ?2, modified_at = ?3, rev = ?4 WHERE id = ?5"), rusqlite::params![value, names_json(&names), cs::now_ms(), rev, id]).map_err(storage)?;
            Ok(Saved { rev, to: WriteTarget::Library, count: 1 })
        })
    }

    /// The song's file now holds these tag fields as the library has them (Crate wrote them into its own copy and read them back): the library value becomes the
    /// file value (`tags_read`) and the fields leave `edited_fields`, so they are no longer "edited in Crate only". The values themselves do not change. Fields
    /// that were not edited are left alone; `count` is the number cleared. Refused for a user-data field.
    pub fn mark_written(&self, role: Role, uid: Uid, fields: Vec<Field>) -> Result<Saved, Refused> {
        if fields.iter().any(|f| !f.is_tag()) {
            return Err(refused(ErrorCode::Storage("not a tag field".into()), "Only a tag field can be written to the file."));
        }
        self.run_value(role, move |b| {
            let tx = b.tx();
            let (id, ef): (i64, String) = tx
                .query_row("SELECT id, edited_fields FROM record WHERE uid = ?1", [&uid[..]], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(storage)?
                .ok_or_else(|| refused(ErrorCode::NotFound, "That song is not in the library."))?;
            let mut names = names_of(&ef);
            let todo: Vec<&str> = fields.iter().map(|f| f.column()).filter(|c| names.iter().any(|n| n == c)).collect();
            if todo.is_empty() {
                let rev: i64 = tx.query_row("SELECT rev FROM record WHERE id = ?1", [id], |r| r.get(0)).map_err(storage)?;
                return Ok(Saved { rev, to: WriteTarget::Library, count: 0 });
            }
            for col in &todo {
                tx.execute(&format!("UPDATE record SET tags_read = json_set(coalesce(tags_read, '{{}}'), '$.{col}', {col}) WHERE id = ?1"), [id]).map_err(storage)?;
            }
            names.retain(|n| !todo.contains(&n.as_str()));
            let rev = b.next_rev()?;
            tx.execute("UPDATE record SET edited_fields = ?1, modified_at = ?2, rev = ?3 WHERE id = ?4", rusqlite::params![names_json(&names), cs::now_ms(), rev, id]).map_err(storage)?;
            Ok(Saved { rev, to: WriteTarget::Library, count: todo.len() })
        })
    }
}
