//! NLP utilities for token name/symbol analysis

use anyhow::Result;
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

/// NLP processor for token name/symbol analysis
pub struct NLPProcessor {
    stop_words: HashSet<String>,
    stemmer: Stemmer,
    keyword_weights: HashMap<String, f64>,
}

impl NLPProcessor {
    pub fn new() -> Self {
        let mut stop_words = HashSet::new();
        stop_words.extend([
            "the", "a", "an", "and", "or", "but", "in", "on", "at", "to", "for", "of", "with",
            "by", "from", "up", "down", "out", "off", "over", "under", "again", "further",
            "then", "once", "here", "there", "when", "where", "why", "how", "all", "any",
            "both", "each", "few", "more", "most", "other", "some", "such", "no", "nor",
            "not", "only", "own", "same", "so", "than", "too", "very", "can", "will",
            "just", "should", "now", "new", "old", "big", "small", "high", "low", "long",
            "short", "great", "little", "own", "other", "old", "right", "big", "high",
        ].iter().map(|s| s.to_string()));

        let mut keyword_weights = HashMap::new();
        // High weight keywords (strong signals)
        for kw in ["ai", "gpt", "llm", "agent", "bot", "meme", "pepe", "doge", "shib",
                   "moon", "gem", "alpha", "beta", "gamma", "delta", "omega",
                   "sol", "eth", "btc", "defi", "nft", "game", "meta", "web3",
                   "pump", "dump", "rug", "honeypot", "snipe", "sniper", "bundle",
                   "jito", "mev", "arbitrage", "flashloan", "liquidity", "pool"] {
            keyword_weights.insert(kw.to_string(), 1.0);
        }
        // Medium weight
        for kw in ["coin", "token", "crypto", "blockchain", "smart", "contract",
                   "dao", "governance", "stake", "yield", "farm", "swap", "dex"] {
            keyword_weights.insert(kw.to_string(), 0.7);
        }
        // Low weight
        for kw in ["new", "launch", "launching", "fair", "stealth", "presale",
                   "whale", "wallet", "holder", "volume", "liquidity", "market"] {
            keyword_weights.insert(kw.to_string(), 0.4);
        }

        Self {
            stop_words,
            stemmer: Stemmer::new(),
            keyword_weights,
        }
    }

    /// Extract keywords from text
    pub fn extract_keywords(&self, text: &str) -> Vec<(String, f64)> {
        let tokens = self.tokenize(text);
        let mut keywords = Vec::new();

        for token in tokens {
            if let Some(&weight) = self.keyword_weights.get(&token) {
                keywords.push((token, weight));
            }
        }

        // Sort by weight descending
        keywords.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        keywords
    }

    /// Tokenize text into words
    fn tokenize(&self, text: &str) -> Vec<String> {
        text.to_lowercase()
            .nfc()
            .chars()
            .collect::<Vec<_>>()
            .split(|c| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .map(|s| s.iter().collect::<String>())
            .filter(|s| s.len() >= 2 && !self.stop_words.contains(s))
            .map(|s| self.stemmer.stem(&s))
            .collect()
    }

    /// Calculate text similarity using TF-IDF cosine similarity
    pub fn text_similarity(&self, text1: &str, text2: &str) -> f64 {
        let tokens1 = self.tokenize(text1);
        let tokens2 = self.tokenize(text2);

        let set1: HashSet<_> = tokens1.into_iter().collect();
        let set2: HashSet<_> = tokens2.into_iter().collect();

        let intersection = set1.intersection(&set2).count();
        let union = set1.union(&set2).count();

        if union == 0 {
            0.0
        } else {
            intersection as f64 / union as f64
        }
    }

    /// Extract entities (cashtags, hashtags, mentions)
    pub fn extract_entities(&self, text: &str) -> EntityExtraction {
        let mut cashtags = Vec::new();
        let mut hashtags = Vec::new();
        let mut mentions = Vec::new();

        for word in text.split_whitespace() {
            if word.starts_with('$') && word.len() > 1 {
                cashtags.push(word[1..].to_uppercase());
            } else if word.starts_with('#') && word.len() > 1 {
                hashtags.push(word[1..].to_lowercase());
            } else if word.starts_with('@') && word.len() > 1 {
                mentions.push(word[1..].to_lowercase());
            }
        }

        EntityExtraction {
            cashtags,
            hashtags,
            mentions,
        }
    }

    /// Calculate sentiment score (-1.0 to 1.0)
    pub fn sentiment_score(&self, text: &str) -> f64 {
        let positive_words = [
            "moon", "pump", "bull", "bullish", "green", "profit", "gain", "win",
            "rocket", "lambo", "diamond", "hands", "hodl", "buy", "long",
            "support", "breakout", "rally", "surge", "spike", "gainz",
        ];

        let negative_words = [
            "dump", "bear", "bearish", "red", "loss", "lose", "crash", "dump",
            "rug", "rugpull", "scam", "honeypot", "sell", "short", "shorting",
            "resistance", "rejection", "crash", "bleed", "tank", "rekt",
        ];

        let text_lower = text.to_lowercase();
        let mut score = 0.0;

        for word in positive_words {
            if text_lower.contains(word) {
                score += 1.0;
            }
        }

        for word in negative_words {
            if text_lower.contains(word) {
                score -= 1.0;
            }
        }

        // Normalize
        (score / 10.0).clamp(-1.0, 1.0)
    }

    /// Detect language
    pub fn detect_language(&self, text: &str) -> Language {
        // Simplified language detection
        let english_words = ["the", "and", "is", "in", "to", "of", "a", "for", "on", "with"];
        let chinese_chars = text.chars().filter(|c| *c as u32 > 0x4E00 && *c as u32 < 0x9FFF).count();

        if chinese_chars > text.len() / 2 {
            Language::Chinese
        } else if text.split_whitespace().any(|w| english_words.contains(&w.to_lowercase().as_str())) {
            Language::English
        } else {
            Language::Unknown
        }
    }
}

/// Stemmer for word normalization
pub struct Stemmer {
    suffixes: Vec<String>,
}

impl Stemmer {
    pub fn new() -> Self {
        Self {
            suffixes: vec![
                "ing".to_string(), "ed".to_string(), "er".to_string(),
                "est".to_string(), "ly".to_string(), "tion".to_string(),
                "sion".to_string(), "ment".to_string(), "ness".to_string(),
                "able".to_string(), "ible".to_string(), "al".to_string(),
                "ful".to_string(), "ous".to_string(), "ive".to_string(),
                "ize".to_string(), "ise".to_string(), "ify".to_string(),
            ],
        }
    }

    pub fn stem(&self, word: &str) -> String {
        if word.len() <= 3 {
            return word.to_string();
        }

        let mut word = word.to_string();
        for suffix in &self.suffixes {
            if word.ends_with(suffix) && word.len() > suffix.len() + 2 {
                word.truncate(word.len() - suffix.len());
                break;
            }
        }
        word
    }
}

/// Extracted entities
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EntityExtraction {
    pub cashtags: Vec<String>,
    pub hashtags: Vec<String>,
    pub mentions: Vec<String>,
}

/// Language detection
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    English,
    Chinese,
    Japanese,
    Korean,
    Spanish,
    French,
    German,
    Russian,
    Arabic,
    Unknown,
}

/// Text vectorizer for ML features
pub struct TextVectorizer {
    vocab: HashMap<String, usize>,
    idf: HashMap<String, f64>,
    max_features: usize,
    min_df: usize,
    max_df: f64,
}

impl TextVectorizer {
    pub fn new(max_features: usize) -> Self {
        Self {
            vocab: HashMap::new(),
            idf: HashMap::new(),
            max_features,
            min_df: 2,
            max_df: 0.95,
        }
    }

    pub fn fit(&mut self, texts: &[String]) {
        let mut df = HashMap::new();
        let n_docs = texts.len();

        for text in texts {
            let tokens: HashSet<String> = self.tokenize(text).into_iter().collect();
            for token in tokens {
                *df.entry(token).or_insert(0) += 1;
            }
        }

        // Filter by document frequency
        let mut vocab = Vec::new();
        for (token, count) in df {
            let df_ratio = count as f64 / self.max_features as f64;
            if count >= self.min_df && df_ratio <= self.max_df {
                vocab.push(token);
            }
        }

        // Sort by document frequency descending
        vocab.sort_by(|a, b| {
            // Would need document frequencies for proper sorting
            a.cmp(b)
        });

        // Truncate to max_features
        vocab.truncate(self.max_features);

        // Build vocabulary
        for (idx, token) in vocab.into_iter().enumerate() {
            self.vocab.insert(token, idx);
        }

        // Calculate IDF
        let n_docs = 1.0; // Placeholder
        for (token, &idx) in &self.vocab {
            let df = 1; // Would need actual document frequencies
            self.idf.insert(token.clone(), (n_docs / df as f64).ln());
        }
    }

    fn tokenize(&self, text: &str) -> Vec<String> {
        text.to_lowercase()
            .chars()
            .collect::<Vec<_>>()
            .split(|c| !c.is_alphanumeric())
            .filter(|s| !s.is_empty() && s.len() >= 2)
            .map(|s| s.iter().collect::<String>())
            .collect()
    }

    pub fn transform(&self, text: &str) -> Vec<f64> {
        let tokens = self.tokenize(text);
        let mut vector = vec![0.0; self.vocab.len()];

        let mut tf = HashMap::new();
        for token in tokens {
            *tf.entry(token).or_insert(0) += 1;
        }

        let total = tf.values().sum::<usize>() as f64;
        for (token, count) in tf {
            if let Some(&idx) = self.vocab.get(&token) {
                let tf_val = count as f64 / tf.len() as f64;
                let idf = self.idf.get(&token).copied().unwrap_or(1.0);
                vector[idx] = tf_val * idf;
            }
        }

        // L2 normalize
        let norm: f64 = vector.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm > 0.0 {
            for v in &mut vector {
                *v /= norm;
            }
        }

        vector
    }

    pub fn transform_batch(&self, texts: &[String]) -> Vec<Vec<f64>> {
        texts.iter().map(|t| self.transform(t)).collect()
    }
}

/// Topic modeling for narrative detection
pub struct TopicModel {
    n_topics: usize,
    n_iterations: usize,
    alpha: f64,
    beta: f64,
}

impl TopicModel {
    pub fn new(n_topics: usize) -> Self {
        Self {
            n_topics,
            n_iterations: 100,
            alpha: 0.1,
            beta: 0.01,
        }
    }

    /// Fit LDA model (simplified)
    pub fn fit(&mut self, documents: &[Vec<String>]) -> Result<TopicModelResult, anyhow::Error> {
        // Simplified LDA - in production would use proper implementation
        let n_docs = documents.len();
        let mut topics = Vec::new();

        for i in 0..self.n_topics {
            topics.push(Topic {
                topic_id: i,
                words: vec![],
                weight: 1.0 / self.n_topics as f64,
            });
        }

        Ok(TopicModelResult {
            topics,
            doc_topics: vec![vec![1.0 / self.n_topics as f64; self.n_topics]; documents.len()],
            perplexity: 0.0,
        })
    }

    pub fn transform(&self, documents: &[Vec<String>]) -> Vec<Vec<f64>> {
        documents.iter()
            .map(|_| vec![1.0 / self.n_topics as f64; self.n_topics])
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicModelResult {
    pub topics: Vec<Topic>,
    pub doc_topics: Vec<Vec<f64>>,
    pub perplexity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Topic {
    pub topic_id: usize,
    pub words: Vec<(String, f64)>,
    pub weight: f64,
}

/// Named entity recognition for crypto entities
pub struct CryptoNER {
    token_patterns: HashMap<String, EntityType>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    Token,
    Protocol,
    Exchange,
    Wallet,
    Address,
    Chain,
    Person,
    Organization,
    Date,
    Amount,
    Percentage,
}

impl CryptoNER {
    pub fn new() -> Self {
        let mut patterns = HashMap::new();

        // Common token symbols
        for token in ["BTC", "ETH", "SOL", "BNB", "ADA", "DOT", "AVAX", "MATIC",
                      "LINK", "UNI", "AAVE", "COMP", "MKR", "SNX", "YFI", "SUSHI"] {
            patterns.insert(token.to_string(), EntityType::Token);
        }

        // Protocols
        for protocol in ["uniswap", "sushiswap", "pancakeswap", "curve", "balancer",
                         "aave", "compound", "makerdao", "yearn", "convex"] {
            patterns.insert(protocol.to_string(), EntityType::Protocol);
        }

        // Exchanges
        for exchange in ["binance", "coinbase", "kraken", "bybit", "okx", "kucoin",
                         "gate", "mexc", "bitget", "bingx"] {
            patterns.insert(exchange.to_string(), EntityType::Exchange);
        }

        Self { token_patterns: patterns }
    }

    pub fn extract_entities(&self, text: &str) -> Vec<(String, EntityType, usize, usize)> {
        let mut entities = Vec::new();
        let text_lower = text.to_lowercase();

        for (pattern, entity_type) in &self.token_patterns {
            let mut start = 0;
            while let Some(pos) = text_lower[ start..].find(&pattern.to_lowercase()) {
                let actual_pos = start + pos;
                entities.push((pattern.clone(), *entity_type, actual_pos, actual_pos + pattern.len()));
                start = actual_pos + 1;
            }
        }

        entities.sort_by_key(|e| e.2);
        entities
    }
}