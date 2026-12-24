-- Entregas em andamento, com um aceite por envio. Ao terminar, viram uma linha do histórico.
CREATE TABLE connect_deliveries (
    id TEXT PRIMARY KEY,
    fingerprint TEXT NOT NULL REFERENCES connect_peers(fingerprint) ON DELETE CASCADE,
    -- Identificador combinado entre os dois computadores.
    offer TEXT NOT NULL,
    incoming INTEGER NOT NULL CHECK (incoming IN (0,1)),
    peer_name TEXT NOT NULL,
    title TEXT NOT NULL,
    items INTEGER NOT NULL CHECK (items > 0),
    size INTEGER NOT NULL CHECK (size >= 0),
    accepted INTEGER NOT NULL DEFAULT 0 CHECK (accepted IN (0,1)),
    next INTEGER NOT NULL DEFAULT 0,
    bytes INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0,
    -- Cancelada aqui e ainda não avisada ao outro computador.
    closing INTEGER NOT NULL DEFAULT 0 CHECK (closing IN (0,1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    -- Origem: caminhos escolhidos, ou o item do Memory que foi pedido.
    sources TEXT,
    shared TEXT,
    -- Destino: pasta escolhida, arquivo parcial e item que ele contém.
    directory TEXT,
    partial TEXT,
    roots TEXT NOT NULL DEFAULT '{}',
    part_path TEXT,
    part_size INTEGER,
    saved_path TEXT,
    UNIQUE (fingerprint, incoming, offer)
) STRICT;
CREATE TABLE connect_delivery_items (
    delivery TEXT NOT NULL REFERENCES connect_deliveries(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    path TEXT NOT NULL,
    source TEXT NOT NULL,
    -- Vazio em uma pasta sem conteúdo.
    size INTEGER,
    modified INTEGER,
    PRIMARY KEY (delivery, position)
) STRICT, WITHOUT ROWID;
ALTER TABLE connect_transfers ADD COLUMN items INTEGER NOT NULL DEFAULT 1;
ALTER TABLE connect_transfers ADD COLUMN skipped INTEGER NOT NULL DEFAULT 0;
ALTER TABLE connect_transfers ADD COLUMN offer TEXT;
ALTER TABLE connect_transfers ADD COLUMN sources TEXT;
-- Chave anterior do mesmo computador, para religar o cadastro depois de um novo pareamento.
ALTER TABLE connect_peers ADD COLUMN previous TEXT;
-- Identidade usada pelo Connect. Ela não muda quando a Memória é recriada.
ALTER TABLE connect_settings ADD COLUMN installation TEXT;
-- Identidade da Memória vista agora e a última que a pessoa reconheceu na tela.
ALTER TABLE connect_settings ADD COLUMN memory_now TEXT;
ALTER TABLE connect_settings ADD COLUMN memory_seen TEXT;
