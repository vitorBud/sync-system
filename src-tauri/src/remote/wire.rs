//! O que dois computadores trocam numa sessão de acesso remoto. O Connect já conferiu quem é o
//! par antes de qualquer mensagem daqui.

use std::{io, time::Duration};

use serde::{Deserialize, Serialize};

use super::password::Secret;

/// Uma mensagem de quem vê. Todas são curtas.
pub(crate) const MAX_MESSAGE: usize = 4 * 1024;
/// Um quadro inteiro. Um quadro-chave de uma tela 4K fica bem abaixo disto.
pub(crate) const MAX_PACKET: usize = 8 * 1024 * 1024;
const MAX_TEXT: usize = 64;

/// O que quem quer ver pede. O computador controlado pode conceder menos.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Ask {
    pub(crate) control: bool,
    pub(crate) audio: bool,
    /// Sessão que caiu há pouco, para voltar sem perguntar de novo.
    pub(crate) resume: Option<String>,
    /// Entra sem ninguém aceitar. Só com `Feature::RemotePassword`: a 0.8.0 não conhece o campo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) password: Option<Secret>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Platform {
    Macos,
    Windows,
    Other,
}

impl Platform {
    pub(crate) fn here() -> Self {
        match std::env::consts::OS {
            "macos" => Self::Macos,
            "windows" => Self::Windows,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(
    tag = "result",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Answer {
    Started {
        session: String,
        control: bool,
        audio: bool,
        /// O controle foi pedido e permitido, mas o sistema de lá ainda não o liberou.
        input_blocked: bool,
        platform: Platform,
    },
    /// Este par não tem permissão para ver a tela.
    NotAllowed,
    /// A pessoa de lá recusou.
    Declined,
    /// Ninguém respondeu ao pedido.
    Expired,
    /// Já existe uma sessão ou um pedido.
    Busy,
    Locked,
    /// Falta a permissão de gravação de tela do sistema.
    NeedsScreenPermission,
    /// Este sistema ainda não sabe mostrar a tela, ou a função está desligada lá.
    Unsupported,
    /// O aviso na tela, o atalho ou o registro não puderam ser preparados. Sem eles, nada começa.
    Unsafe,
    /// Senha errada, e quantos erros faltam para a pausa.
    WrongPassword {
        left: u32,
    },
    /// Erros demais. Nenhuma senha é testada durante a pausa.
    PasswordPaused {
        minutes: u32,
    },
    /// O computador de lá não aceita senha deste par, ou o prazo dela acabou.
    PasswordOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum End {
    /// Quem via encerrou.
    Viewer,
    /// Encerrada no computador controlado, pelo botão ou pelo atalho.
    Local,
    Revoked,
    /// A conexão caiu. Só este fim permite voltar sem perguntar.
    Dropped,
    Locked,
    CaptureFailed,
    /// O SYNC de lá foi fechado ou o Connect foi desligado.
    Closed,
    /// Quem via mandou algo que a sessão não aceita.
    Protocol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

/// Um gesto de quem controla. A posição vai de 0 a 65535 na tela escolhida.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "do", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Gesture {
    Move {
        x: u16,
        y: u16,
    },
    Button {
        button: Button,
        down: bool,
    },
    /// Em pixels, para baixo e para a direita.
    Wheel {
        x: i16,
        y: i16,
    },
    /// Tecla pela posição, com os nomes de `KeyboardEvent.code`.
    Key {
        code: String,
        down: bool,
    },
    /// Texto já composto por quem digita, com o layout de lá.
    Text {
        text: String,
    },
}

impl Gesture {
    fn valid(&self) -> bool {
        match self {
            Self::Key { code, .. } => super::keys::known(code),
            Self::Text { text } => {
                !text.is_empty()
                    && text.chars().count() <= MAX_TEXT
                    && !text.chars().any(char::is_control)
            }
            _ => true,
        }
    }
}

/// Como a tela deve vir. `height` zero usa o tamanho original.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Quality {
    /// Baixa a resolução sozinha quando a rede não acompanha.
    pub(crate) auto: bool,
    pub(crate) height: u16,
    pub(crate) fps: u8,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            auto: true,
            height: 1080,
            fps: 60,
        }
    }
}

impl Quality {
    fn valid(self) -> bool {
        matches!(self.height, 0 | 720 | 1080 | 1440) && matches!(self.fps, 30 | 60)
    }
}

/// De quem vê para o computador controlado.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Message {
    /// `rtt` é a última ida e volta medida, em milissegundos.
    Ping {
        at: u32,
        rtt: Option<u32>,
    },
    Gesture {
        gesture: Gesture,
    },
    Display {
        id: u32,
    },
    Quality {
        quality: Quality,
    },
    /// O vídeo daqui perdeu a sequência e precisa recomeçar.
    Refresh,
    Bye,
}

impl Message {
    pub(crate) fn parse(data: &[u8]) -> Option<Self> {
        serde_json::from_slice(data).ok().filter(Self::valid)
    }

    pub(crate) fn valid(&self) -> bool {
        match self {
            Self::Gesture { gesture } => gesture.valid(),
            Self::Quality { quality } => quality.valid(),
            _ => true,
        }
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Display {
    pub(crate) id: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) primary: bool,
}

/// Avisos que seguem junto com o vídeo.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Notice {
    Pong {
        at: u32,
    },
    Displays {
        displays: Vec<Display>,
        current: u32,
    },
    /// O que está sendo enviado agora.
    Pace {
        height: u16,
        kbps: u32,
    },
    /// O controle foi retirado durante a sessão.
    ControlOff,
    Ended {
        end: End,
    },
}

/// Primeiro byte de um pacote do computador controlado.
pub(crate) const VIDEO: u8 = 1;
pub(crate) const AUDIO: u8 = 2;
pub(crate) const NOTICE: u8 = 3;
/// Tipo, marca de quadro-chave e instante em microssegundos.
pub(crate) const HEADER: usize = 10;

fn packet(kind: u8, key: bool, at_us: u64, data: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(HEADER + data.len());
    packet.extend([kind, key as u8]);
    packet.extend(at_us.to_le_bytes());
    packet.extend(data);
    packet
}

/// Vídeo H.264 em Annex B, com SPS e PPS em cada quadro-chave.
pub(crate) fn video(key: bool, at_us: u64, data: &[u8]) -> Vec<u8> {
    packet(VIDEO, key, at_us, data)
}

/// Som em PCM de 16 bits, dois canais, 48 kHz.
pub(crate) fn audio(at_us: u64, data: &[u8]) -> Vec<u8> {
    packet(AUDIO, false, at_us, data)
}

pub(crate) fn notice(notice: &Notice) -> Vec<u8> {
    packet(
        NOTICE,
        false,
        0,
        &serde_json::to_vec(notice).unwrap_or_default(),
    )
}

pub(crate) fn read_notice(packet: &[u8]) -> Option<Notice> {
    (packet.first() == Some(&NOTICE))
        .then(|| serde_json::from_slice(packet.get(HEADER..)?).ok())
        .flatten()
}

/// Permissões de um par sobre este computador. Todas começam desligadas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Permission {
    pub(crate) view: bool,
    pub(crate) control: bool,
    pub(crate) audio: bool,
}

/// O que vale agora para um par: as permissões e desde quando ele pode entrar com senha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Standing {
    pub(crate) permission: Permission,
    /// Muda quando a senha é trocada, e então quem entrou com a anterior sai.
    pub(crate) unattended: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Guest {
    pub(crate) fingerprint: String,
    pub(crate) name: String,
}

/// Uma conexão autenticada com o par, já dentro do TLS do Connect.
pub(crate) trait Link: Send {
    fn send(&mut self, data: &[u8]) -> io::Result<()>;
    /// `None` quando nada chegou no prazo.
    fn receive(&mut self, wait: Duration, limit: usize) -> io::Result<Option<Vec<u8>>>;
    fn answer(&mut self, answer: Answer) -> io::Result<()>;
    /// O outro lado continua ali, em silêncio?
    fn waiting(&mut self) -> io::Result<()>;
    /// Relê a confiança e as permissões. `None` quando o par ou a rota deixou de valer, e um erro
    /// quando não foi possível conferir. Uma falha daqui não é uma revogação.
    fn standing(&self) -> io::Result<Option<Standing>>;
    /// Confere a senha e conta os erros. Devolve o `unattended` que ela abriu.
    fn password(&mut self, secret: &Secret) -> io::Result<Result<i64, Answer>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_gestures_are_accepted() {
        let parse = |text: &str| Message::parse(text.as_bytes());
        assert!(
            parse(r#"{"type":"gesture","gesture":{"do":"key","code":"KeyA","down":true}}"#)
                .is_some()
        );
        assert!(parse(r#"{"type":"gesture","gesture":{"do":"text","text":"ção"}}"#).is_some());
        for bad in [
            r#"{"type":"gesture","gesture":{"do":"key","code":"Power","down":true}}"#,
            r#"{"type":"gesture","gesture":{"do":"text","text":"a\nb"}}"#,
            r#"{"type":"gesture","gesture":{"do":"text","text":""}}"#,
            r#"{"type":"gesture","gesture":{"do":"run","command":"sh"}}"#,
            r#"{"type":"quality","quality":{"auto":true,"height":9000,"fps":60}}"#,
            r#"{"type":"ping","at":1,"rtt":null,"extra":1}"#,
            "{}",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
        let long = "a".repeat(MAX_TEXT + 1);
        assert!(!Gesture::Text { text: long }.valid());
    }

    #[test]
    fn a_request_without_a_password_stays_as_the_older_version_knows_it() {
        let ask = Ask {
            control: true,
            audio: false,
            resume: None,
            password: None,
        };
        let text = serde_json::to_string(&ask).unwrap();
        assert_eq!(text, r#"{"control":true,"audio":false,"resume":null}"#);
        assert_eq!(serde_json::from_str::<Ask>(&text).unwrap(), ask);
        let secret = Some(Secret::new("varanda-azul-42"));
        let ask = Ask {
            password: secret,
            ..ask
        };
        assert!(!format!("{ask:?}").contains("varanda"));
        let text = serde_json::to_string(&ask).unwrap();
        assert_eq!(serde_json::from_str::<Ask>(&text).unwrap(), ask);
    }

    #[test]
    fn packets_carry_their_kind_and_time() {
        let data = video(true, 0x0102, b"nal");
        assert_eq!(
            (data[0], data[1], data[2], &data[HEADER..]),
            (VIDEO, 1, 2, &b"nal"[..])
        );
        let ended = Notice::Ended { end: End::Local };
        assert_eq!(read_notice(&notice(&ended)), Some(ended));
        assert_eq!(read_notice(&data), None);
    }
}
