//! Conversas, nomes curtos e consentimentos, num banco próprio deste computador.

use std::{io, path::Path, sync::Mutex};

use rusqlite::{params, Connection, OptionalExtension, Row};
use uuid::Uuid;

use super::model::{Body, Category, Conversation, ProviderId, Target, Usage};
use crate::{
    core::{backup, database, diagnostics},
    memory::connect_fold as fold,
};

const SOURCE: backup::Source = backup::Source {
    name: "assistant",
    file: "assistant.sqlite3",
    application_id: 0x53594153,
    supported: 1,
};
/// Aumente quando o aviso de consentimento mudar de sentido. Os anteriores deixam de valer.
pub(super) const CONSENT_VERSION: i64 = 1;
const TITLE_CHARS: usize = 60;

pub(crate) struct Store(Mutex<Connection>);

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Provider {
    pub(super) model: Option<String>,
    pub(super) key_saved: bool,
    /// Vazio quando não há consentimento em vigor.
    pub(super) consent: Option<Vec<Category>>,
    pub(super) consent_at_utc_ms: Option<i64>,
}

pub(super) struct Message {
    pub(super) id: i64,
    pub(super) at_utc_ms: i64,
    pub(super) body: Body,
}

pub(super) struct NewConversation<'a> {
    pub(super) title: &'a str,
    pub(super) provider: ProviderId,
    pub(super) model: &'a str,
    pub(super) system: &'a str,
    pub(super) tools: &'a serde_json::Value,
}

const COLUMNS: &str = "id,title,provider,model,system,tools,updated_at_utc_ms,input_tokens,\
                       output_tokens,token_limit";

fn invalid() -> rusqlite::Error {
    rusqlite::Error::InvalidQuery
}

fn conversation(row: &Row<'_>) -> rusqlite::Result<Conversation> {
    let tools: serde_json::Value =
        serde_json::from_str(&row.get::<_, String>(5)?).map_err(|_| invalid())?;
    Ok(Conversation {
        id: row.get(0)?,
        title: row.get(1)?,
        provider: ProviderId::from_key(&row.get::<_, String>(2)?).ok_or_else(invalid)?,
        model: row.get(3)?,
        system: row.get(4)?,
        has_tools: tools.as_array().is_some_and(|tools| !tools.is_empty()),
        tools,
        updated_at_utc_ms: row.get(6)?,
        usage: Usage {
            input: row.get(7)?,
            output: row.get(8)?,
        },
        token_limit: row.get(9)?,
    })
}

pub(super) fn title(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= TITLE_CHARS {
        return words;
    }
    let short: String = words.chars().take(TITLE_CHARS - 1).collect();
    format!("{}…", short.trim_end())
}

/// Sem criar nada: quem nunca usou o Assistente não ganha um banco vazio.
pub(super) fn exists(directory: &Path) -> bool {
    directory.join(SOURCE.file).is_file()
}

impl Store {
    pub(super) fn open(directory: &Path) -> io::Result<Self> {
        database::open(directory, &SOURCE, &[include_str!("schema.sql")])
            .map(|connection| Self(Mutex::new(connection)))
    }

    fn with<T>(&self, run: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> io::Result<T> {
        let connection = self
            .0
            .lock()
            .map_err(|_| io::Error::other("assistant database unavailable"))?;
        run(&connection).map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => io::ErrorKind::NotFound.into(),
            other => io::Error::other(other),
        })
    }

    pub(super) fn measure(&self) -> Option<diagnostics::Database> {
        self.with(|db| {
            let tables = [
                ("conversations", "SELECT count(*) FROM conversation"),
                ("messages", "SELECT count(*) FROM message"),
            ];
            diagnostics::measure(db, "assistant", 0, &tables)
        })
        .ok()
    }

    pub(super) fn compact(&self) -> bool {
        self.with(|db| Ok(diagnostics::compact_if_worthwhile(db)))
            .unwrap_or(false)
    }

    /// Conversas em que o título ou uma mensagem contém o termo, das mais novas às mais antigas.
    pub(super) fn conversations(&self, term: &str) -> io::Result<Vec<Conversation>> {
        let term = fold(term.trim());
        self.with(|db| {
            let mut statement = db.prepare_cached(&format!(
                "SELECT {COLUMNS}, EXISTS(SELECT 1 FROM message
                     WHERE conversation_id=conversation.id AND instr(folded,?1)>0)
                 FROM conversation ORDER BY updated_at_utc_ms DESC, id"
            ))?;
            let rows =
                statement.query_map([&term], |row| Ok((conversation(row)?, row.get(10)?)))?;
            rows.filter(|row| {
                row.as_ref()
                    .map_or(true, |(item, matched): &(Conversation, bool)| {
                        *matched || fold(&item.title).contains(&term)
                    })
            })
            .take(200)
            .map(|row| row.map(|(item, _)| item))
            .collect()
        })
    }

    pub(super) fn conversation(&self, id: &str) -> io::Result<Conversation> {
        self.with(|db| {
            db.query_row(
                &format!("SELECT {COLUMNS} FROM conversation WHERE id=?1"),
                [id],
                conversation,
            )
        })
    }

    pub(super) fn create(&self, new: &NewConversation<'_>, now: i64) -> io::Result<String> {
        let id = Uuid::new_v4().to_string();
        self.with(|db| {
            db.execute(
                "INSERT INTO conversation(id,title,provider,model,system,tools,created_at_utc_ms,
                     updated_at_utc_ms,token_limit)
                 SELECT ?1,?2,?3,?4,?5,?6,?7,?7,token_limit FROM preference",
                params![
                    id,
                    title(new.title),
                    new.provider.key(),
                    new.model,
                    new.system,
                    new.tools.to_string(),
                    now
                ],
            )
        })?;
        Ok(id)
    }

    pub(super) fn rename(&self, id: &str, name: &str) -> io::Result<()> {
        let name = title(name);
        if name.is_empty() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.changed(|db| {
            db.execute(
                "UPDATE conversation SET title=?2 WHERE id=?1",
                params![id, name],
            )
        })
    }

    /// Falha quando a conversa não existe mais.
    fn changed(&self, run: impl FnOnce(&Connection) -> rusqlite::Result<usize>) -> io::Result<()> {
        match self.with(run)? {
            0 => Err(io::ErrorKind::NotFound.into()),
            _ => Ok(()),
        }
    }

    pub(super) fn delete(&self, id: &str) -> io::Result<()> {
        self.changed(|db| db.execute("DELETE FROM conversation WHERE id=?1", [id]))
    }

    pub(super) fn clear(&self) -> io::Result<()> {
        self.with(|db| db.execute("DELETE FROM conversation", []).map(|_| ()))
    }

    pub(super) fn raise_limit(&self, id: &str) -> io::Result<()> {
        self.changed(|db| {
            db.execute(
                "UPDATE conversation SET token_limit=input_tokens+output_tokens
                     +(SELECT token_limit FROM preference) WHERE id=?1",
                [id],
            )
        })
    }

    pub(super) fn messages(&self, id: &str) -> io::Result<Vec<Message>> {
        self.with(|db| {
            let mut statement = db.prepare_cached(
                "SELECT id,at_utc_ms,body FROM message WHERE conversation_id=?1 ORDER BY id",
            )?;
            let rows = statement.query_map([id], |row| {
                Ok(Message {
                    id: row.get(0)?,
                    at_utc_ms: row.get(1)?,
                    body: serde_json::from_str(&row.get::<_, String>(2)?).map_err(|_| invalid())?,
                })
            })?;
            rows.collect()
        })
    }

    pub(super) fn append(&self, id: &str, body: &Body, now: i64) -> io::Result<()> {
        let text = serde_json::to_string(body)?;
        let usage = match body {
            Body::Assistant { usage, .. } => *usage,
            _ => Usage::default(),
        };
        self.with(|db| {
            let transaction = db.unchecked_transaction()?;
            transaction.execute(
                "INSERT INTO message(conversation_id,at_utc_ms,body,folded) VALUES (?1,?2,?3,?4)",
                params![id, now, text, fold(body.searchable())],
            )?;
            transaction.execute(
                "UPDATE conversation SET updated_at_utc_ms=?2,input_tokens=input_tokens+?3,
                     output_tokens=output_tokens+?4 WHERE id=?1",
                params![id, now, usage.input, usage.output],
            )?;
            transaction.commit()
        })
    }

    /// Apaga o que veio depois da última pergunta, para tentar de novo. O gasto continua contado.
    pub(super) fn rewind(&self, id: &str) -> io::Result<()> {
        let last = self
            .messages(id)?
            .into_iter()
            .rfind(|message| matches!(message.body, Body::User { .. }))
            .ok_or(io::ErrorKind::NotFound)?;
        self.with(|db| {
            db.execute(
                "DELETE FROM message WHERE conversation_id=?1 AND id>?2",
                params![id, last.id],
            )
            .map(|_| ())
        })
    }

    /// Nome curto do item nesta conversa. O mesmo item mantém o mesmo nome.
    pub(super) fn reference(&self, id: &str, target: &Target, title: &str) -> io::Result<String> {
        let value = serde_json::to_string(target)?;
        self.with(|db| {
            let known: Option<String> = db
                .query_row(
                    "UPDATE reference SET title=?3 WHERE conversation_id=?1 AND target=?2
                     RETURNING name",
                    params![id, value, title],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(name) = known {
                return Ok(name);
            }
            let prefix = target.prefix();
            db.query_row(
                "INSERT INTO reference(conversation_id,name,target,title)
                 SELECT ?1, ?2||(1+count(*)), ?3, ?4 FROM reference
                 WHERE conversation_id=?1 AND substr(name,1,1)=?2 RETURNING name",
                params![id, prefix.to_string(), value, title],
                |row| row.get(0),
            )
        })
    }

    pub(super) fn target(&self, id: &str, name: &str) -> io::Result<Option<(Target, String)>> {
        self.with(|db| {
            db.query_row(
                "SELECT target,title FROM reference WHERE conversation_id=?1 AND name=?2",
                params![id, name],
                |row| {
                    let target =
                        serde_json::from_str(&row.get::<_, String>(0)?).map_err(|_| invalid())?;
                    Ok((target, row.get(1)?))
                },
            )
            .optional()
        })
    }

    pub(super) fn provider(&self, id: ProviderId) -> io::Result<Provider> {
        self.with(|db| {
            db.query_row(
                "SELECT model,key_saved,consent_version,consent_at_utc_ms,categories
                 FROM provider WHERE id=?1",
                [id.key()],
                |row| {
                    let current = row.get::<_, Option<i64>>(2)? == Some(CONSENT_VERSION);
                    // Uma lista que esta versão não entende vale como nenhuma autorização.
                    let categories = serde_json::from_str(&row.get::<_, String>(4)?).ok();
                    Ok(Provider {
                        model: row.get(0)?,
                        key_saved: row.get(1)?,
                        consent: categories.filter(|_| current),
                        consent_at_utc_ms: row.get::<_, Option<i64>>(3)?.filter(|_| current),
                    })
                },
            )
            .optional()
            .map(Option::unwrap_or_default)
        })
    }

    pub(super) fn set_model(&self, id: ProviderId, model: &str) -> io::Result<()> {
        self.with(|db| {
            db.execute(
                "INSERT INTO provider(id,model) VALUES (?1,?2)
                 ON CONFLICT(id) DO UPDATE SET model=excluded.model",
                params![id.key(), model],
            )
            .map(|_| ())
        })
    }

    pub(super) fn set_key_saved(&self, id: ProviderId, saved: bool) -> io::Result<()> {
        self.with(|db| {
            db.execute(
                "INSERT INTO provider(id,key_saved) VALUES (?1,?2)
                 ON CONFLICT(id) DO UPDATE SET key_saved=excluded.key_saved",
                params![id.key(), saved],
            )
            .map(|_| ())
        })
    }

    pub(super) fn set_consent(
        &self,
        id: ProviderId,
        categories: Option<&[Category]>,
        now: i64,
    ) -> io::Result<()> {
        let list = serde_json::to_string(categories.unwrap_or_default())?;
        self.with(|db| {
            db.execute(
                "INSERT INTO provider(id,consent_version,consent_at_utc_ms,categories)
                 VALUES (?1,?2,?3,?4)
                 ON CONFLICT(id) DO UPDATE SET consent_version=excluded.consent_version,
                     consent_at_utc_ms=excluded.consent_at_utc_ms,categories=excluded.categories",
                params![
                    id.key(),
                    categories.map(|_| CONSENT_VERSION),
                    categories.map(|_| now),
                    list
                ],
            )
            .map(|_| ())
        })
    }

    pub(super) fn preference(&self) -> io::Result<(Option<ProviderId>, i64)> {
        self.with(|db| {
            db.query_row("SELECT provider,token_limit FROM preference", [], |row| {
                let provider: Option<String> = row.get(0)?;
                Ok((
                    provider.as_deref().and_then(ProviderId::from_key),
                    row.get(1)?,
                ))
            })
        })
    }

    pub(super) fn set_preference(
        &self,
        provider: Option<ProviderId>,
        token_limit: i64,
    ) -> io::Result<()> {
        self.with(|db| {
            db.execute(
                "UPDATE preference SET provider=?1,token_limit=?2",
                params![provider.map(ProviderId::key), token_limit],
            )
            .map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> Body {
        Body::User {
            text: text.into(),
            context: String::new(),
            offset_minutes: 0,
        }
    }

    fn answer(text: &str) -> Body {
        Body::Assistant {
            text: text.into(),
            calls: Vec::new(),
            native: None,
            problem: None,
            usage: Usage {
                input: 10,
                output: 5,
            },
        }
    }

    fn create(store: &Store, title: &str, now: i64) -> String {
        let new = NewConversation {
            title,
            provider: ProviderId::Anthropic,
            model: "modelo",
            system: "instruções",
            tools: &serde_json::json!([]),
        };
        store.create(&new, now).unwrap()
    }

    #[test]
    fn conversations_are_searched_renamed_rewound_and_deleted_with_everything_in_them() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::open(directory.path()).unwrap();
        let first = create(&store, &"palavra ".repeat(20), 1);
        let second = create(&store, "Outra conversa", 2);
        assert_eq!(
            store.conversation(&first).unwrap().title.chars().count(),
            60
        );
        store
            .append(&first, &user("Onde está o Relatório?"), 3)
            .unwrap();
        store
            .append(&first, &answer("Está em Documentos."), 4)
            .unwrap();
        let ids = |term: &str| -> Vec<String> {
            let found = store.conversations(term).unwrap();
            found.into_iter().map(|item| item.id).collect()
        };
        assert_eq!(ids(""), [first.clone(), second.clone()]);
        assert_eq!(ids("RELATORIO"), [first.clone()]);
        assert_eq!(ids("outra"), [second.clone()]);
        assert!(store.rename(&second, "  ").is_err());
        store.rename(&second, "Relatório mensal").unwrap();
        assert_eq!(ids("relatorio"), [first.clone(), second.clone()]);

        store.rewind(&first).unwrap();
        assert_eq!(store.messages(&first).unwrap().len(), 1);
        // O que já foi gasto não volta.
        let usage = store.conversation(&first).unwrap().usage;
        assert_eq!((usage.input, usage.output), (10, 5));
        store.raise_limit(&first).unwrap();
        assert_eq!(store.conversation(&first).unwrap().token_limit, 200_015);

        let device = Target::Device {
            registered: None,
            fingerprint: None,
        };
        let game = |id: &str| Target::Game { id: id.into() };
        assert_eq!(store.reference(&first, &game("a"), "A").unwrap(), "g1");
        assert_eq!(store.reference(&first, &game("b"), "B").unwrap(), "g2");
        assert_eq!(store.reference(&first, &game("a"), "A2").unwrap(), "g1");
        assert_eq!(store.reference(&first, &device, "Aqui").unwrap(), "d1");
        assert_eq!(
            store.target(&first, "g1").unwrap(),
            Some((game("a"), "A2".into()))
        );
        // Um nome só vale dentro da conversa dele.
        assert_eq!(store.target(&second, "g1").unwrap(), None);

        store.delete(&first).unwrap();
        assert!(store.delete(&first).is_err());
        let left: i64 = store
            .with(|db| {
                db.query_row(
                    "SELECT (SELECT count(*) FROM message)+(SELECT count(*) FROM reference)",
                    [],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn consent_starts_absent_and_an_older_notice_no_longer_counts() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::open(directory.path()).unwrap();
        let read = || store.provider(ProviderId::Anthropic).unwrap();
        assert_eq!(read(), Provider::default());
        store.set_model(ProviderId::Anthropic, "m").unwrap();
        store.set_key_saved(ProviderId::Anthropic, true).unwrap();
        assert!(read().consent.is_none());

        store
            .set_consent(ProviderId::Anthropic, Some(&[Category::Files]), 7)
            .unwrap();
        assert_eq!(read().consent, Some(vec![Category::Files]));
        assert!(store
            .provider(ProviderId::Openai)
            .unwrap()
            .consent
            .is_none());
        store
            .with(|db| db.execute("UPDATE provider SET consent_version=0", []))
            .unwrap();
        assert!(read().consent.is_none());
        store.set_consent(ProviderId::Anthropic, None, 8).unwrap();
        assert!(read().consent.is_none());
        assert!(read().key_saved);
    }
}
