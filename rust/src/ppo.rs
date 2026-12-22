//! A CPU V1 actor-critic implementation of the SWB masked PPO objective.
//! The tanh MLP has a separate checkpoint format from PyTorch recurrent models.
use crate::{
    Repository,
    opening::battle::{
        Battle,
        rl::{ACTION_SIZE, Environment, Policy},
    },
    rng::Random,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
struct Config {
    seed: u64,
    classes: [i64; 2],
    decks: Option<[Vec<i64>; 2]>,
    hidden_size: usize,
    rollout_steps: usize,
    minibatch_size: usize,
    update_epochs: usize,
    learning_rate: f64,
    gamma: f64,
    gae_lambda: f64,
    clip_ratio: f64,
    value_coefficient: f64,
    entropy_coefficient: f64,
    max_grad_norm: f64,
    max_agent_steps_per_episode: usize,
    max_game_turns: u32,
    mulligan: bool,
    structured: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            seed: 0,
            classes: [1, 1],
            decks: None,
            hidden_size: 64,
            rollout_steps: 256,
            minibatch_size: 128,
            update_epochs: 2,
            learning_rate: 3e-4,
            gamma: 0.99,
            gae_lambda: 0.95,
            clip_ratio: 0.2,
            value_coefficient: 0.5,
            entropy_coefficient: 0.01,
            max_grad_norm: 0.5,
            max_agent_steps_per_episode: 256,
            max_game_turns: 200,
            mulligan: true,
            structured: false,
        }
    }
}
impl Config {
    fn validate(&self) -> Result<(), String> {
        if !(1..=4096).contains(&self.hidden_size)
            || self.rollout_steps == 0
            || self.minibatch_size == 0
            || self.update_epochs == 0
            || self.learning_rate <= 0.
            || !(0.0..=1.).contains(&self.gamma)
            || !(0.0..=1.).contains(&self.gae_lambda)
            || self.clip_ratio <= 0.
            || self.clip_ratio >= 1.
            || self.value_coefficient < 0.
            || self.entropy_coefficient < 0.
            || self.max_grad_norm <= 0.
            || self.max_game_turns == 0
            || self.max_agent_steps_per_episode == 0
        {
            return Err("invalid PPO configuration".into());
        }
        Ok(())
    }
}

#[derive(Deserialize, Clone)]
struct Decision {
    episode_id: u64,
    player_id: usize,
    value: f64,
    #[serde(default)]
    reward: f64,
    #[serde(default = "yes")]
    trainable: bool,
}
fn yes() -> bool {
    true
}
impl Decision {
    fn key(&self) -> (u64, usize) {
        (self.episode_id, self.player_id)
    }
}
type Bootstrap = BTreeMap<(u64, usize), f64>;

// The next transition from a seat need not be adjacent in the rollout.
fn advantages(
    data: &[Decision],
    bootstrap: &Bootstrap,
    c: &Config,
) -> Result<(Vec<f64>, Vec<f64>), String> {
    let mut state = BTreeMap::new();
    let mut a = vec![0.; data.len()];
    let mut returns = vec![0.; data.len()];
    let mut count = 0;
    for (i, d) in data.iter().enumerate().rev() {
        if d.player_id > 1 {
            return Err("invalid player_id".into());
        }
        if !d.trainable {
            continue;
        }
        let key = d.key();
        let (value, prev) = state
            .get(&key)
            .copied()
            .unwrap_or_else(|| (bootstrap.get(&key).copied().unwrap_or_default(), 0.));
        let delta = d.reward + c.gamma * value - d.value;
        a[i] = delta + c.gamma * c.gae_lambda * prev;
        returns[i] = a[i] + d.value;
        state.insert(key, (d.value, a[i]));
        count += 1;
    }
    if count == 0 {
        return Err("no trainable transitions".into());
    }
    let mean = a.iter().sum::<f64>() / count as f64;
    let var = a
        .iter()
        .zip(data)
        .filter(|(_, d)| d.trainable)
        .map(|(v, _)| (v - mean).powi(2))
        .sum::<f64>()
        / count as f64;
    for (v, d) in a.iter_mut().zip(data) {
        if d.trainable {
            *v = (*v - mean) / var.sqrt().max(1e-8);
        }
    }
    Ok((a, returns))
}

struct Distribution {
    p: Vec<f64>,
    logp: Vec<f64>,
    entropy: f64,
}
impl Distribution {
    fn new(logits: &[f64], mask: &[bool]) -> Result<Self, String> {
        if logits.len() != mask.len() || !mask.contains(&true) {
            return Err("empty or mismatched mask".into());
        }
        let best = logits
            .iter()
            .zip(mask)
            .filter(|(_, b)| **b)
            .map(|(x, _)| *x)
            .fold(f64::NEG_INFINITY, f64::max);
        let mut p = logits
            .iter()
            .zip(mask)
            .map(|(x, b)| if *b { (x - best).exp() } else { 0. })
            .collect::<Vec<_>>();
        let total = p.iter().sum::<f64>();
        if !total.is_finite() || total <= 0. {
            return Err("invalid action logits".into());
        }
        let log_total = total.ln();
        let mut logp = vec![0.; p.len()];
        let mut entropy = 0.;
        for (i, prob) in p.iter_mut().enumerate() {
            if mask[i] {
                *prob /= total;
                logp[i] = logits[i] - best - log_total;
                if *prob > 0. {
                    entropy -= *prob * logp[i]
                }
            }
        }
        Ok(Self { p, logp, entropy })
    }
    fn sample(&self, rng: &mut Random) -> usize {
        let mut draw = rng.random();
        let mut last = 0;
        for (i, &p) in self.p.iter().enumerate() {
            if p > 0. {
                last = i;
                if draw < p {
                    return i;
                }
                draw -= p;
            }
        }
        last
    }
    fn greedy(&self) -> usize {
        self.p
            .iter()
            .enumerate()
            .fold(0, |best, (i, p)| if *p > self.p[best] { i } else { best })
    }
    fn policy_gradient(
        &self,
        action: usize,
        old_logp: f64,
        adv: f64,
        c: &Config,
    ) -> (f64, Vec<f64>) {
        let ratio = (self.logp[action] - old_logp).exp();
        let raw = ratio * adv;
        let clipped = ratio.clamp(1. - c.clip_ratio, 1. + c.clip_ratio) * adv;
        let slope = if raw <= clipped { -raw } else { 0. };
        let grad = self
            .p
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                if p == 0. {
                    return 0.;
                }
                slope * (f64::from(u8::from(i == action)) - p)
                    + c.entropy_coefficient * p * (self.logp[i] + self.entropy)
            })
            .collect();
        (-raw.min(clipped), grad)
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Model {
    inputs: usize,
    hidden: usize,
    step: u64,
    #[serde(with = "bits")]
    weights: Vec<f64>,
    #[serde(with = "bits")]
    first: Vec<f64>,
    #[serde(with = "bits")]
    second: Vec<f64>,
}
// JSON float parsing can lose a low bit. Preserve exact optimizer state.
mod bits {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    pub fn serialize<S: Serializer>(v: &[f64], s: S) -> Result<S::Ok, S::Error> {
        v.iter()
            .map(|x| x.to_bits())
            .collect::<Vec<_>>()
            .serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f64>, D::Error> {
        Ok(Vec::<u64>::deserialize(d)?
            .into_iter()
            .map(f64::from_bits)
            .collect())
    }
}
struct Forward {
    h: Vec<f64>,
    value: f64,
    dist: Distribution,
}
struct Sample {
    x: Vec<f64>,
    mask: Vec<bool>,
    action: usize,
    old_logp: f64,
}
fn dense(row: &[f64], x: &[f64]) -> f64 {
    row[x.len()] + row.iter().zip(x).map(|(w, x)| w * x).sum::<f64>()
}
fn add_grad(row: &mut [f64], x: &[f64], d: f64) {
    row[x.len()] += d;
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // The bias is not part of the vector. No FMA or change in summation order.
        unsafe { add_grad_avx(&mut row[..x.len()], x, d) };
        return;
    }
    for (g, v) in row.iter_mut().zip(x) {
        *g += d * v;
    }
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn add_grad_avx(row: &mut [f64], x: &[f64], d: f64) {
    use std::arch::x86_64::*;
    let (rows, tail) = row.as_chunks_mut::<4>();
    let (features, rest) = x.as_chunks::<4>();
    for (g, v) in rows.iter_mut().zip(features) {
        // Each chunk contains exactly four values and the slices cannot alias.
        unsafe {
            let product = _mm256_mul_pd(_mm256_set1_pd(d), _mm256_loadu_pd(v.as_ptr()));
            let sum = _mm256_add_pd(_mm256_loadu_pd(g.as_ptr()), product);
            _mm256_storeu_pd(g.as_mut_ptr(), sum);
        }
    }
    for (g, v) in tail.iter_mut().zip(rest) {
        *g += d * v;
    }
}

#[test]
fn gradient_matches_scalar_including_tail_and_bias() {
    for n in [0, 1, 3, 4, 5, 7, 32, 65, 304] {
        let x: Vec<_> = (0..n).map(|i| i as f64 / 7.0 - 2.3).collect();
        let mut gradient = vec![-0.3; n + 1];
        let mut expected = gradient.clone();
        let d = 1.003;
        for i in 0..n {
            expected[i] += d * x[i];
        }
        expected[n] += d;
        add_grad(&mut gradient, &x, d);
        for (a, b) in gradient.iter().zip(expected) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
    }
}
impl Model {
    // Each output row ends with its bias. The last row is the value head.
    fn size(inputs: usize, h: usize) -> usize {
        h * (inputs + 1) + (ACTION_SIZE + 1) * (h + 1)
    }
    fn new(inputs: usize, c: &Config) -> Self {
        let hidden = c.hidden_size;
        let mut rng = Random::new(c.seed);
        let n = Self::size(inputs, hidden);
        let mut weights = Vec::with_capacity(n);
        for (cols, rows) in [(inputs, hidden), (hidden, ACTION_SIZE + 1)] {
            let limit = 1. / (cols as f64).sqrt();
            weights.extend((0..rows * (cols + 1)).map(|_| (rng.random() * 2. - 1.) * limit))
        }
        Self {
            inputs,
            hidden,
            weights,
            first: vec![0.; n],
            second: vec![0.; n],
            step: 0,
        }
    }
    fn check(&self, inputs: usize, c: &Config) -> Result<(), String> {
        let n = Self::size(inputs, c.hidden_size);
        if self.inputs != inputs
            || self.hidden != c.hidden_size
            || [&self.weights, &self.first, &self.second]
                .iter()
                .any(|v| v.len() != n || v.iter().any(|x| !x.is_finite()))
            || self.second.iter().any(|x| *x < 0.)
        {
            return Err("incompatible or invalid model state".into());
        }
        Ok(())
    }
    fn hash(&self) -> String {
        let mut hash = Sha256::new();
        for w in &self.weights {
            hash.update(w.to_le_bytes());
        }
        format!("{:x}", hash.finalize())
    }
    fn forward(&self, x: &[f64], mask: &[bool]) -> Result<Forward, String> {
        if x.len() != self.inputs || mask.len() != ACTION_SIZE {
            return Err("unexpected V1 shape".into());
        }
        let (encoder, heads) = self.weights.split_at(self.hidden * (self.inputs + 1));
        let h = encoder
            .chunks_exact(self.inputs + 1)
            .map(|r| dense(r, x).tanh())
            .collect::<Vec<_>>();
        let rows = heads.chunks_exact(self.hidden + 1);
        let logits = rows
            .zip(mask)
            .map(|(r, b)| if *b { dense(r, &h) } else { 0. })
            .collect::<Vec<_>>();
        let value = dense(&heads[ACTION_SIZE * (self.hidden + 1)..], &h);
        Ok(Forward {
            value,
            h,
            dist: Distribution::new(&logits, mask)?,
        })
    }
    fn backward(
        &self,
        g: &mut [f64],
        s: &Sample,
        adv: f64,
        target: f64,
        c: &Config,
    ) -> Result<[f64; 3], String> {
        let f = self.forward(&s.x, &s.mask)?;
        let (policy, mut grad) = f.dist.policy_gradient(s.action, s.old_logp, adv, c);
        let err = f.value - target;
        grad.push(2. * c.value_coefficient * err);
        let split = self.hidden * (self.inputs + 1);
        let (encoder, heads) = g.split_at_mut(split);
        let mut dh = vec![0.; self.hidden];
        for (i, d) in grad.into_iter().enumerate() {
            if d == 0. {
                continue;
            }
            let offset = i * (self.hidden + 1);
            add_grad(&mut heads[offset..], &f.h, d);
            for (dst, w) in dh.iter_mut().zip(&self.weights[split + offset..]) {
                *dst += d * w;
            }
        }
        for ((row, h), d) in encoder.chunks_exact_mut(self.inputs + 1).zip(f.h).zip(dh) {
            add_grad(row, &s.x, d * (1. - h * h));
        }
        Ok([policy, err * err, f.dist.entropy])
    }
    fn adam(&mut self, g: &mut [f64], batch: usize, c: &Config) -> Result<f64, String> {
        for d in g.iter_mut() {
            *d /= batch as f64
        }
        let norm = g.iter().map(|x| x * x).sum::<f64>().sqrt();
        if !norm.is_finite() {
            return Err("nonfinite gradient".into());
        }
        let clip = (c.max_grad_norm / (norm + 1e-6)).min(1.);
        self.step = self.step.checked_add(1).ok_or("optimizer overflow")?;
        let b1 = 1. - 0.9_f64.powf(self.step as f64);
        let b2 = 1. - 0.999_f64.powf(self.step as f64);
        for (i, d) in g.iter().enumerate() {
            let grad = d * clip;
            self.first[i] = 0.9 * self.first[i] + 0.1 * grad;
            self.second[i] = 0.999 * self.second[i] + 0.001 * grad * grad;
            self.weights[i] -=
                c.learning_rate * (self.first[i] / b1) / ((self.second[i] / b2).sqrt() + 1e-8);
            if !self.weights[i].is_finite() {
                return Err("nonfinite model parameters".into());
            }
        }
        Ok(norm)
    }
}

/// One immutable pool per run. Every match owns its RNG, queues, hands and history.
pub struct Pool<'a> {
    repo: &'a Repository,
    config: Config,
    rules: crate::rulebook::RuleBook,
    programs: std::sync::Arc<BTreeMap<i64, crate::rulebook::compiler::Program>>,
    candidates: [Vec<i64>; 2],
}
impl<'a> Pool<'a> {
    pub fn structured(
        repo: &'a Repository,
        classes: [i64; 2],
        decks: Option<[Vec<i64>; 2]>,
        limit: usize,
    ) -> Result<Self, String> {
        Self::new(
            repo,
            &Config {
                structured: true,
                classes,
                decks,
                max_agent_steps_per_episode: limit,
                ..Config::default()
            },
        )
    }
    fn new(repo: &'a Repository, c: &Config) -> Result<Self, String> {
        c.validate()?;
        let rules = if c.structured {
            crate::rulebook::RuleBook::load(std::path::Path::new("data/rules"))
                .map_err(|e| e.to_string())?
        } else {
            Default::default()
        };
        let programs = std::sync::Arc::new(rules.compile(repo));
        let candidates = if let Some(fixed) = &c.decks {
            fixed.clone()
        } else {
            c.classes.map(|class| {
                if c.structured {
                    programs
                        .keys()
                        .filter(|id| {
                            repo.get(**id).is_some_and(|card| {
                                card.initial_eligible()
                                    && (card.class_id == 0 || card.class_id == class)
                            })
                        })
                        .flat_map(|&id| [id; 3])
                        .collect()
                } else {
                    repo.training_pool(Some(class), None)
                        .iter()
                        .cycle()
                        .take(40)
                        .map(|card| card.card_id)
                        .collect()
                }
            })
        };
        Ok(Self {
            repo,
            config: c.clone(),
            rules,
            programs,
            candidates,
        })
    }
    pub fn environment(&self, seed: u64) -> Result<Environment<'a>, String> {
        let c = &self.config;
        let mut decks = self.candidates.clone();
        if c.structured && c.decks.is_none() {
            let mut rng = Random::new(seed);
            for deck in &mut decks {
                rng.shuffle(deck);
                deck.truncate(40);
            }
        }
        let game = Battle::with_programs(
            self.repo,
            seed,
            c.classes,
            decks,
            c.mulligan,
            &self.rules,
            self.programs.clone(),
        )?;
        Environment::new(
            game,
            Some(c.max_game_turns),
            Some(c.max_agent_steps_per_episode),
        )
    }
}

const FORMAT: &str = "swb-v1-mlp-adam-1";
#[derive(Serialize, Deserialize)]
struct Checkpoint {
    format: String,
    source: Value,
    config: Config,
    model: Model,
    updates: u64,
    episode: u64,
    actions: Vec<usize>,
}
impl Checkpoint {
    fn restore<'a>(&self, pool: &Pool<'a>) -> Result<Environment<'a>, String> {
        if self.format != FORMAT || self.source != pool.repo.snapshot {
            return Err("checkpoint format or database mismatch".into());
        }
        let c = &self.config;
        c.validate()?;
        let mut env = pool.environment(c.seed.wrapping_add(self.episode))?;
        self.model.check(env.game().observation(0)?.len(), c)?;
        for &action in &self.actions {
            env.step(action)?;
        }
        if env.truncated() || env.game().winner().is_some() {
            return Err("checkpoint ends after an episode boundary".into());
        }
        Ok(env)
    }

    fn train<'a>(&mut self, pool: &Pool<'a>, env: &mut Environment<'a>) -> Result<Value, String> {
        let c = &self.config;
        // A fresh deterministic stream per update makes restart independent of evaluation.
        let mut rng = Random::new(c.seed.wrapping_add(self.updates) ^ 0x613a_926f_75ee_f421);
        let mut records = Vec::new();
        let mut batch = Vec::new();
        let mut boot = Bootstrap::new();
        let mut last = [None::<usize>; 2];
        let mut wins = [0usize; 2];
        let mut truncated = 0;
        for i in 0..c.rollout_steps {
            let game = env.game();
            let player = game.active();
            let x = game.observation(player)?;
            let mask = game.mask();
            let f = self.model.forward(&x, &mask)?;
            let action = f.dist.sample(&mut rng);
            env.step(action)?;
            self.actions.push(action);
            last[player] = Some(i);
            records.push(Decision {
                episode_id: self.episode,
                player_id: player,
                value: f.value,
                reward: 0.,
                trainable: true,
            });
            batch.push(Sample {
                x,
                mask,
                action,
                old_logp: f.dist.logp[action],
            });
            let winner = env.game().winner();
            if let Some(w) = winner {
                wins[w] += 1;
                for (seat, idx) in last.iter().enumerate() {
                    if let Some(k) = idx {
                        records[*k].reward = if seat == w { 1. } else { -1. };
                    }
                }
            } else if env.truncated() || i + 1 == c.rollout_steps {
                for seat in 0..2 {
                    let v = self
                        .model
                        .forward(&env.game().observation(seat)?, &env.game().mask())?
                        .value;
                    boot.insert((self.episode, seat), v);
                }
            }
            if winner.is_some() || env.truncated() {
                truncated += usize::from(env.truncated());
                self.episode = self.episode.checked_add(1).ok_or("episode overflow")?;
                self.actions.clear();
                last = [None; 2];
                *env = pool.environment(c.seed.wrapping_add(self.episode))?;
            }
        }
        let (a, returns) = advantages(&records, &boot, c)?;
        let mut order = (0..batch.len()).collect::<Vec<_>>();
        let mut sums = [0.; 4];
        let mut batches = 0;
        let mut grad = vec![0.; self.model.weights.len()];
        for _ in 0..c.update_epochs {
            rng.shuffle(&mut order);
            for ids in order.chunks(c.minibatch_size) {
                grad.fill(0.);
                for &index in ids {
                    let metrics = self.model.backward(
                        &mut grad,
                        &batch[index],
                        a[index],
                        returns[index],
                        c,
                    )?;
                    for (dst, v) in sums.iter_mut().zip(metrics) {
                        *dst += v / ids.len() as f64;
                    }
                }
                sums[3] += self.model.adam(&mut grad, ids.len(), c)?;
                batches += 1;
            }
        }
        self.updates = self.updates.checked_add(1).ok_or("update overflow")?;
        let [policy, value, entropy, norm] = sums.map(|v| v / batches as f64);
        if sums.iter().any(|v| !v.is_finite()) {
            return Err("non-finite PPO metrics".into());
        }
        Ok(
            json!({"update":self.updates,"policy_loss":policy,"value_loss":value,"entropy":entropy,"grad_norm":norm,"wins":wins,"truncations":truncated,"minibatches":batches}),
        )
    }
    fn evaluate(&self, pool: &Pool<'_>, games: usize, opponent: Policy) -> Result<Value, String> {
        let mut wins = [0usize; 2];
        let mut steps = 0;
        let mut truncations = 0;
        for i in 0..games {
            let seed = (self.config.seed ^ 0xd36c_a920_42e3_1911).wrapping_add(i as u64);
            let mut rng = Random::new(!seed);
            let mut env = pool.environment(seed)?;
            let seat = i % 2;
            while env.game().winner().is_none() && !env.truncated() {
                let game = env.game();
                let action = if game.active() == seat {
                    self.model
                        .forward(&game.observation(seat)?, &game.mask())?
                        .dist
                        .greedy()
                } else {
                    game.baseline(&mut rng, opponent, 3)?
                };
                env.step(action)?;
                steps += 1;
            }
            if let Some(w) = env.game().winner() {
                wins[usize::from(w != seat)] += 1
            } else {
                truncations += 1;
            }
        }
        Ok(
            json!({"games":games,"wins":wins,"win_order":["learner","baseline"],"truncations":truncations,"steps":steps}),
        )
    }
}

fn parse<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
pub fn run(repo: &Repository, input: &Value) -> Result<Value, String> {
    if !input.is_object() {
        return Err("expected a PPO request object".into());
    }
    match input.get("op").and_then(Value::as_str).unwrap_or("train") {
        "masked" => {
            let logits: Vec<f64> = parse(&input["logits"])?;
            let mask: Vec<bool> = parse(&input["mask"])?;
            let dist = Distribution::new(&logits, &mask)?;
            return Ok(json!({"probabilities":dist.p,"entropy":dist.entropy}));
        }
        "gae" => {
            let records: Vec<Decision> = parse(&input["records"])?;
            let bootstrap: Vec<Decision> = input
                .get("bootstrap")
                .map(parse)
                .transpose()?
                .unwrap_or_default();
            let boot = bootstrap
                .iter()
                .map(|d| (d.key(), d.value))
                .collect::<Bootstrap>();
            let config: Config = parse(input)?;
            config.validate()?;
            let (a, r) = advantages(&records, &boot, &config)?;
            return Ok(json!({"advantages":a,"returns":r}));
        }
        "train" | "eval" => {}
        _ => return Err("unknown PPO operation".into()),
    }
    let mut cp: Checkpoint = if let Some(v) = input.get("checkpoint") {
        let cp: Checkpoint = parse(v)?;
        let config = json!(cp.config);
        for (name, expected) in config.as_object().unwrap() {
            if input.get(name).is_some_and(|provided| provided != expected) {
                return Err(format!("checkpoint configuration mismatch: {name}"));
            }
        }
        cp
    } else {
        let config: Config = parse(input)?;
        config.validate()?;
        let inputs = crate::opening::battle::rl::OBS_SIZE;
        let model = Model::new(inputs, &config);
        Checkpoint {
            format: FORMAT.into(),
            config,
            model,
            updates: 0,
            episode: 0,
            actions: vec![],
            source: repo.snapshot.clone(),
        }
    };
    let pool = Pool::new(repo, &cp.config)?;
    let mut env = cp.restore(&pool)?;
    let eval = input["op"] == "eval";
    let updates: usize = input
        .get("updates")
        .map(parse)
        .transpose()?
        .unwrap_or(usize::from(!eval));
    if eval && updates > 0 {
        return Err("eval must have zero updates".into());
    }
    let eval_games: usize = input
        .get("eval_games")
        .map(parse)
        .transpose()?
        .unwrap_or(if eval { 2 } else { 0 });
    let opponent: Policy = input
        .get("eval_opponent")
        .map(parse)
        .transpose()?
        .unwrap_or_default();
    let mut metrics = vec![];
    for _ in 0..updates {
        metrics.push(cp.train(&pool, &mut env)?);
    }
    let evaluation = cp.evaluate(&pool, eval_games, opponent)?;
    let steps = cp
        .updates
        .checked_mul(cp.config.rollout_steps as u64)
        .ok_or("step overflow")?;
    let mut output = json!({"format":FORMAT,"metrics":metrics,"evaluation":evaluation,"agent_steps":steps,
"completed_episodes":cp.episode,"adam_steps":cp.model.step,"updates":cp.updates,"model_sha256":cp.model.hash(),
"observation_size":cp.model.inputs,"action_size":ACTION_SIZE,"parameter_count":cp.model.weights.len(),"config":cp.config});
    if input
        .get("include_checkpoint")
        .map(parse::<bool>)
        .transpose()?
        .unwrap_or(false)
    {
        output["checkpoint"] = serde_json::to_value(cp).map_err(|e| e.to_string())?;
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-11, "{a} != {b}");
    }
    #[test]
    fn torch_masked_entropy_and_clipped_gradient() {
        // PyTorch float64 Categorical with invalid logits replaced by -1e9.
        let d = Distribution::new(&[0.2, 999., -0.7, 1.1], &[true, false, true, true]).unwrap();
        for (p, expected) in d.p.iter().zip([
            0.25865372792635066,
            0.,
            0.10516075815365387,
            0.6361855139199953,
        ]) {
            near(*p, expected);
        }
        near(d.entropy, 0.8743427894316911);
        let (loss, g) = d.policy_gradient(0, -0.8, -0.7, &Config::default());
        near(loss, 0.56);
        for (actual, expected) in g.iter().zip([
            -0.0012361637943012968,
            0.,
            -0.001449033516615611,
            0.002685197310916909,
        ]) {
            near(*actual, expected);
        }
        assert!(Distribution::new(&[1.], &[false]).is_err());
        assert!(Distribution::new(&[1., 2.], &[true]).is_err());
    }
    #[test]
    fn separate_seat_gae_with_bootstrap() {
        let rows = [
            (0, 0, 0.1, 0.),
            (0, 1, -0.15, 0.),
            (0, 0, 0.2, 1.),
            (0, 1, 0.75, -1.),
            (1, 1, 0.4, 0.),
        ];
        let data = rows.map(|(episode_id, player_id, value, reward)| Decision {
            episode_id,
            player_id,
            value,
            reward,
            trainable: true,
        });
        let (a, r) =
            advantages(&data, &BTreeMap::from([((1, 1), 0.55)]), &Config::default()).unwrap();
        for (actual, expected) in a.into_iter().zip([
            1.0007644510596023,
            -0.6170251834997026,
            0.9499240291913296,
            -1.6223592200962746,
            0.2886959233450454,
        ]) {
            near(actual, expected);
        }
        for (actual, expected) in r.into_iter().zip([0.9504, -0.903375, 1., -1., 0.5445]) {
            near(actual, expected);
        }
    }
    #[test]
    fn actor_and_value_derivatives() {
        let c = Config {
            hidden_size: 3,
            ..Config::default()
        };
        let mut model = Model::new(2, &c);
        let mut mask = vec![false; ACTION_SIZE];
        mask[0] = true;
        mask[6] = true;
        let x = vec![0.41, -0.8];
        let old_logp = model.forward(&x, &mask).unwrap().dist.logp[6];
        let sample = Sample {
            x,
            mask,
            action: 6,
            old_logp,
        };
        let mut g = vec![0.; model.weights.len()];
        model.backward(&mut g, &sample, 0.63, -0.7, &c).unwrap();
        let objective = |m: &Model| {
            let f = m.forward(&sample.x, &sample.mask).unwrap();
            -0.63 * (f.dist.logp[6] - old_logp).exp()
                + c.value_coefficient * (f.value + 0.7).powi(2)
                - c.entropy_coefficient * f.dist.entropy
        };
        for (index, expected) in g.iter().enumerate() {
            let original = model.weights[index];
            model.weights[index] = original + 1e-6;
            let plus = objective(&model);
            model.weights[index] = original - 1e-6;
            let minus = objective(&model);
            model.weights[index] = original;
            assert!(((plus - minus) / 2e-6 - expected).abs() < 1e-7);
        }
    }
    #[test]
    fn resume_in_flight_after_json_round_trip() {
        let repo = Repository::open("../data/cards.sqlite3").unwrap();
        let mut request = json!({"classes":[2,1],"seed":103,"updates":0,"hidden_size":5,"rollout_steps":15,
"minibatch_size":7,"max_agent_steps_per_episode":21,"include_checkpoint":true});
        let initial = run(&repo, &request).unwrap();
        request["updates"] = json!(1);
        let one = run(&repo, &request).unwrap();
        assert_ne!(initial["model_sha256"], one["model_sha256"]);
        assert_eq!(one["adam_steps"], 6);
        let checkpoint: Value = serde_json::from_str(&one["checkpoint"].to_string()).unwrap();
        let resumed = run(
            &repo,
            &json!({"checkpoint":checkpoint,"updates":1,"include_checkpoint":true}),
        )
        .unwrap();
        request["updates"] = json!(2);
        let full = run(&repo, &request).unwrap();
        assert_eq!(full["checkpoint"], resumed["checkpoint"]);
        assert_eq!(full["metrics"][1], resumed["metrics"][0]);
        assert_eq!(full["completed_episodes"], 1);
        assert_eq!(full["agent_steps"], 30);
        let mut broken = one["checkpoint"].clone();
        broken["model"]["weights"] = json!([]);
        assert!(run(&repo, &json!({"checkpoint":broken})).is_err());
    }
}
