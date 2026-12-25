//! Arquivos iguais: primeiro o tamanho, depois uma amostra e por fim o conteúdo inteiro.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use ring::digest::{Context, SHA256};

use super::{
    disk::{self, Print},
    work::{Cancelled, Work},
};

const SAMPLE: u64 = 64 * 1024;
const PIECE: usize = 1 << 20;

pub(super) type Digest = [u8; 32];

pub(super) enum Content {
    Done(Digest),
    /// Mudou, sumiu ou não pôde ser lido.
    Unusable,
}

fn finish(context: Context) -> Digest {
    let mut digest = [0; 32];
    digest.copy_from_slice(context.finish().as_ref());
    digest
}

/// O arquivo aberto ainda é o da análise?
fn unchanged(path: &Path, file: &File, print: &Print) -> bool {
    let same = |metadata: io::Result<fs::Metadata>| {
        metadata.is_ok_and(|metadata| {
            let now = disk::facts(path, &metadata);
            metadata.is_file() && !now.cloud && now.print == *print
        })
    };
    same(file.metadata()) && same(fs::symlink_metadata(path))
}

/// Lê o começo, o meio e o fim. Basta para separar quase todos os que só têm o mesmo tamanho.
fn sample(path: &Path, print: &Print) -> Option<Digest> {
    let mut file = disk::open(path).ok()?;
    if !unchanged(path, &file, print) {
        return None;
    }
    let mut context = Context::new(&SHA256);
    let mut buffer = Vec::with_capacity(SAMPLE as usize);
    let last = print.size.saturating_sub(SAMPLE);
    for at in [0, last / 2, last] {
        file.seek(SeekFrom::Start(at)).ok()?;
        buffer.clear();
        (&mut file).take(SAMPLE).read_to_end(&mut buffer).ok()?;
        context.update(&buffer);
    }
    Some(finish(context))
}

/// O conteúdo inteiro, conferindo que o arquivo não mudou antes nem durante a leitura.
pub(super) fn whole(
    path: &Path,
    print: &Print,
    step: &mut dyn FnMut(u64) -> Result<(), Cancelled>,
) -> Result<Content, Cancelled> {
    let Ok(mut file) = disk::open(path) else {
        return Ok(Content::Unusable);
    };
    if !unchanged(path, &file, print) {
        return Ok(Content::Unusable);
    }
    let mut context = Context::new(&SHA256);
    let mut buffer = vec![0; PIECE];
    let mut size = 0;
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                context.update(&buffer[..read]);
                size += read as u64;
                step(read as u64)?;
            }
            Err(problem) if problem.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Ok(Content::Unusable),
        }
    }
    if size != print.size || !unchanged(path, &file, print) {
        return Ok(Content::Unusable);
    }
    Ok(Content::Done(finish(context)))
}

fn split<K: std::hash::Hash + Eq>(
    group: Vec<usize>,
    mut key: impl FnMut(usize) -> Result<Option<K>, Cancelled>,
) -> Result<Vec<Vec<usize>>, Cancelled> {
    let mut parts: HashMap<K, Vec<usize>> = HashMap::new();
    for index in group {
        if let Some(key) = key(index)? {
            parts.entry(key).or_default().push(index);
        }
    }
    Ok(parts.into_values().filter(|part| part.len() > 1).collect())
}

/// Grupos de arquivos idênticos, por posição na lista recebida.
pub(super) fn find(
    files: &[(std::path::PathBuf, Print)],
    work: &Work,
) -> Result<Vec<Vec<usize>>, Cancelled> {
    let mut sizes = split((0..files.len()).collect(), |index| {
        Ok(Some(files[index].1.size))
    })?;
    // Do maior para o menor: numa análise longa, o que mais importa sai primeiro.
    sizes.sort_by_key(|group| std::cmp::Reverse(files[group[0]].1.size));
    let mut likely = Vec::new();
    for group in sizes {
        likely.extend(split(group, |index| {
            work.step()?;
            let (path, print) = &files[index];
            Ok(sample(path, print))
        })?);
    }
    let total = likely
        .iter()
        .map(|group| files[group[0]].1.size * group.len() as u64)
        .sum();
    work.compare(total);
    let mut found = Vec::new();
    for group in likely {
        let mut names = std::collections::HashSet::new();
        found.extend(split(group, |index| {
            let (path, print) = &files[index];
            // No Windows, só aqui dá para saber que dois nomes são o mesmo arquivo.
            let own = disk::open(path).and_then(|file| disk::identity(&file));
            if !own.is_ok_and(|(disk, number, links)| links == 1 && names.insert((disk, number))) {
                work.compared(print.size);
                return Ok(None);
            }
            let mut read = 0;
            let result = whole(path, print, &mut |bytes| {
                read += bytes;
                work.compared(bytes);
                work.step()
            })?;
            work.compared(print.size.saturating_sub(read));
            Ok(match result {
                Content::Done(digest) => Some(digest),
                Content::Unusable => None,
            })
        })?);
    }
    Ok(found)
}
