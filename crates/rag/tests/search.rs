use async_trait::async_trait;
use rag::{Block, Chunk, Embedder, Error, Index, blocks, chunk};

fn sample() -> Vec<Chunk> {
    let doc = formschema::open(
        include_bytes!("../../../samples/patient-registration.pdf"),
        10,
    )
    .unwrap();
    let all: Vec<Block> = formschema::page_text(&doc)
        .iter()
        .flat_map(|(page, text)| blocks(*page, text))
        .collect();
    chunk(&all)
}

#[tokio::test]
async fn finds_the_note_about_the_irn() {
    let index = Index::build(sample(), None).await;
    let found = index.search("What's a Medicare IRN?", None).await;
    assert_eq!(
        (found[0].page, found[0].heading.as_str()),
        (2, "Medicare card number and IRN")
    );
    assert!(
        found[0]
            .text
            .contains("single digit printed to the left of your name")
    );
    assert!(index.search("parking permit zebra", None).await.is_empty());
}

#[test]
fn long_text_is_split() {
    let text = "This sentence is about forty characters. ".repeat(100);
    let chunks = chunk(&[Block {
        page: 1,
        heading: false,
        text,
    }]);
    assert!(chunks.len() > 2 && chunks.iter().all(|c| c.text.len() <= 1200));
}

/// Two dimensions: medicine words and everything else.
struct Toy;

#[async_trait]
impl Embedder for Toy {
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, Error> {
        Ok(texts
            .iter()
            .map(|t| {
                if t.contains("tablets") || t.contains("inhalers") {
                    vec![1.0, 0.0]
                } else {
                    vec![0.0, 1.0]
                }
            })
            .collect())
    }
}

#[tokio::test]
async fn uses_embeddings_when_available() {
    let index = Index::build(sample(), Some(&Toy)).await;
    let found = index.search("Do I list my tablets?", Some(&Toy)).await;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].heading, "Current medicines");
}
