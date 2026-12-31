use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Pricing {
    pub input_per_million: f64,
    pub output_per_million: f64,
    #[serde(default)]
    pub cache_read_per_million: f64,
    #[serde(default)]
    pub cache_write_per_million: f64,
}

impl Pricing {
    pub fn is_free(self) -> bool {
        self.input_per_million == 0.0
            && self.output_per_million == 0.0
            && self.cache_read_per_million == 0.0
            && self.cache_write_per_million == 0.0
    }

    pub fn estimate_cost(self, usage: Usage) -> f64 {
        let cached = usage.cached_tokens.min(usage.prompt_tokens);
        let uncached = usage.prompt_tokens.saturating_sub(cached);
        (uncached as f64 * self.input_per_million
            + cached as f64 * self.cache_read_per_million
            + usage.cache_write_tokens as f64 * self.cache_write_per_million
            + usage.completion_tokens as f64 * self.output_per_million)
            / 1_000_000.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    #[serde(default)]
    pub cached_tokens: u64,
    #[serde(default)]
    pub cache_write_tokens: u64,
    #[serde(default)]
    pub reasoning_tokens: u64,
}

impl Usage {
    pub fn merge(&mut self, other: Self) {
        self.prompt_tokens = self.prompt_tokens.saturating_add(other.prompt_tokens);
        self.completion_tokens = self.completion_tokens.saturating_add(other.completion_tokens);
        self.total_tokens = self.total_tokens.saturating_add(other.total_tokens);
        self.cached_tokens = self.cached_tokens.saturating_add(other.cached_tokens);
        self.cache_write_tokens = self.cache_write_tokens.saturating_add(other.cache_write_tokens);
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(other.reasoning_tokens);
    }

    pub fn merged(mut self, other: Self) -> Self {
        self.merge(other);
        self
    }

    pub fn cache_hit_rate(self) -> Option<f64> {
        (self.prompt_tokens > 0).then(|| self.cached_tokens as f64 / self.prompt_tokens as f64)
    }

    pub fn context_tokens(self) -> u64 {
        self.prompt_tokens.saturating_add(self.completion_tokens)
    }

    pub fn context_occupancy(self, context_length: u32) -> Option<f64> {
        (context_length > 0).then(|| self.context_tokens() as f64 / context_length as f64)
    }

    pub fn normalized_total(self) -> u64 {
        if self.total_tokens > 0 {
            self.total_tokens
        } else {
            self.context_tokens()
        }
    }
}

#[derive(Debug, Clone)]
pub struct Throughput {
    first_token_at: Option<Instant>,
    finished_at: Option<Instant>,
    samples: VecDeque<(Instant, u64)>,
    estimated_tokens: u64,
    exact_output_tokens: Option<u64>,
}

impl Default for Throughput {
    fn default() -> Self {
        Self {
            first_token_at: None,
            finished_at: None,
            samples: VecDeque::new(),
            estimated_tokens: 0,
            exact_output_tokens: None,
        }
    }
}

impl Throughput {
    pub fn record_text(&mut self, full_text: &str) {
        self.record_text_at(full_text, Instant::now());
    }

    fn record_text_at(&mut self, full_text: &str, now: Instant) {
        if self.finished_at.is_some() {
            return;
        }
        let estimated = estimate_tokens(full_text);
        if estimated == 0 {
            return;
        }
        self.first_token_at.get_or_insert(now);
        self.estimated_tokens = estimated;
        self.samples.push_back((now, estimated));
        let cutoff = now
            .checked_sub(Duration::from_secs(1))
            .unwrap_or(now);
        while self.samples.front().is_some_and(|(at, _)| *at < cutoff) {
            self.samples.pop_front();
        }
    }

    pub fn finish(&mut self, exact_output_tokens: Option<u64>) {
        if self.finished_at.is_some() {
            return;
        }
        self.exact_output_tokens = exact_output_tokens;
        self.finished_at = Some(Instant::now());
    }

    pub fn current_tokens_per_second(&self) -> f64 {
        let Some(&(oldest_at, oldest_tokens)) = self.samples.front() else {
            return 0.0;
        };
        let Some(&(newest_at, newest_tokens)) = self.samples.back() else {
            return 0.0;
        };
        let elapsed = newest_at.saturating_duration_since(oldest_at).as_secs_f64();
        if elapsed <= 0.0 {
            return 0.0;
        }
        newest_tokens.saturating_sub(oldest_tokens) as f64 / elapsed
    }

    pub fn average_tokens_per_second(&self) -> f64 {
        let Some(start) = self.first_token_at else {
            return 0.0;
        };
        let end = self.finished_at.unwrap_or_else(Instant::now);
        let elapsed = end.saturating_duration_since(start).as_secs_f64();
        if elapsed <= 0.0 {
            return 0.0;
        }
        self.exact_output_tokens.unwrap_or(self.estimated_tokens) as f64 / elapsed
    }

    pub fn output_tokens(&self) -> u64 {
        self.exact_output_tokens.unwrap_or(self.estimated_tokens)
    }
}

pub fn estimate_tokens(text: &str) -> u64 {
    if text.is_empty() {
        0
    } else {
        text.chars().count().div_ceil(4) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_separates_cached_and_uncached_input() {
        let pricing = Pricing {
            input_per_million: 2.0,
            output_per_million: 8.0,
            cache_read_per_million: 0.2,
            cache_write_per_million: 1.0,
        };
        let usage = Usage {
            prompt_tokens: 1_000,
            completion_tokens: 500,
            total_tokens: 1_500,
            cached_tokens: 800,
            cache_write_tokens: 100,
            reasoning_tokens: 0,
        };
        let expected = (200.0 * 2.0 + 800.0 * 0.2 + 100.0 * 1.0 + 500.0 * 8.0) / 1_000_000.0;
        assert!((pricing.estimate_cost(usage) - expected).abs() < f64::EPSILON);
    }

    #[test]
    fn usage_merge_saturates_and_computes_rates() {
        let mut usage = Usage {
            prompt_tokens: 100,
            completion_tokens: 20,
            total_tokens: 120,
            cached_tokens: 75,
            cache_write_tokens: 0,
            reasoning_tokens: 0,
        };
        usage.merge(Usage {
            prompt_tokens: 50,
            completion_tokens: 10,
            total_tokens: 60,
            cached_tokens: 25,
            cache_write_tokens: 5,
            reasoning_tokens: 2,
        });
        assert_eq!(usage.normalized_total(), 180);
        assert_eq!(usage.cache_hit_rate(), Some(100.0 / 150.0));
        assert_eq!(usage.context_occupancy(300), Some(0.6));
    }

    #[test]
    fn throughput_uses_a_rolling_window_and_exact_final_count() {
        let start = Instant::now();
        let mut throughput = Throughput::default();
        throughput.record_text_at(&"a".repeat(400), start);
        throughput.record_text_at(&"a".repeat(800), start + Duration::from_millis(500));
        throughput.record_text_at(&"a".repeat(1_200), start + Duration::from_secs(1));
        assert!(throughput.current_tokens_per_second() > 0.0);
        throughput.finish(Some(300));
        assert_eq!(throughput.output_tokens(), 300);
        assert!(throughput.average_tokens_per_second() > 0.0);
    }

    #[test]
    fn token_estimate_is_deterministic() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        assert_eq!(estimate_tokens("äöüß"), 1);
    }
}
