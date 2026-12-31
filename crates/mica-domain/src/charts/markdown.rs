use super::ChartKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeBlock {
    pub index: usize,
    pub language: String,
    pub code: String,
    pub closed: bool,
    pub chart_kind: Option<ChartKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownBlock {
    Text(String),
    Code(CodeBlock),
}

pub fn parse_markdown(text: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let mut text_buffer = String::new();
    let mut fence: Option<CodeBlock> = None;
    let mut next_index = 0;

    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            if let Some(mut current) = fence.take() {
                current.closed = true;
                blocks.push(MarkdownBlock::Code(current));
                continue;
            }
            flush_text(&mut text_buffer, &mut blocks);
            let language = trimmed[3..]
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string();
            let chart_kind = ChartKind::from_language(&language);
            fence = Some(CodeBlock {
                index: next_index,
                language,
                code: String::new(),
                closed: false,
                chart_kind,
            });
            next_index += 1;
            continue;
        }
        if let Some(current) = fence.as_mut() {
            current.code.push_str(line);
        } else {
            text_buffer.push_str(line);
        }
    }

    if let Some(current) = fence.take() {
        blocks.push(MarkdownBlock::Code(current));
    }
    flush_text(&mut text_buffer, &mut blocks);
    blocks
}

fn flush_text(buffer: &mut String, blocks: &mut Vec<MarkdownBlock>) {
    if !buffer.is_empty() {
        blocks.push(MarkdownBlock::Text(std::mem::take(buffer)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_fence_remains_code_until_it_is_closed() {
        let streaming = parse_markdown("Before\n```mermaid\nflowchart LR\n A-->B");
        let Some(MarkdownBlock::Code(block)) = streaming.last() else {
            panic!("expected code block");
        };
        assert!(!block.closed);
        assert_eq!(block.chart_kind, Some(ChartKind::Mermaid));

        let settled = parse_markdown("Before\n```mermaid\nflowchart LR\n A-->B\n```\nAfter");
        assert!(settled.iter().any(|block| matches!(
            block,
            MarkdownBlock::Code(CodeBlock { closed: true, chart_kind: Some(ChartKind::Mermaid), .. })
        )));
    }

    #[test]
    fn fence_indices_are_stable_and_other_languages_stay_code() {
        let blocks = parse_markdown(
            "```rust\nfn main() {}\n```\n```vega-lite\n{\"mark\":\"bar\"}\n```",
        );
        let code: Vec<&CodeBlock> = blocks
            .iter()
            .filter_map(|block| match block {
                MarkdownBlock::Code(code) => Some(code),
                MarkdownBlock::Text(_) => None,
            })
            .collect();
        assert_eq!(code.len(), 2);
        assert_eq!(code[0].index, 0);
        assert_eq!(code[0].chart_kind, None);
        assert_eq!(code[1].index, 1);
        assert_eq!(code[1].chart_kind, Some(ChartKind::VegaLite));
    }
}
