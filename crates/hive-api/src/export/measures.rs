//! The metrics of the export: sums since the export was switched on, in the conventions for
//! generative-AI systems.
//!
//! Each metric is a function of the projections of the export at the time it is sent: the
//! requests and the tool calls whose time is at or after `since` and at or before the time of the
//! batch, summed by their attributes. The time of a request is the time it completed, and the
//! time of a tool call is the time of its end, at which its duration is known. The sums are
//! cumulative from `since`, so a collector that missed one batch loses nothing that the next one
//! does not hold.
//!
//! A series never moves ([`Fixed`]). The steps of a session count once the tree holds the start
//! of the session, under its harness and its provider, or once the bound `late` passed since a
//! batch first found them, under a series with no harness and no provider, where they stay when
//! the start comes later. A request counts under the model that it asked for as that stood the
//! first time that it was counted. So a sum never counts a request twice.
//!
//! Where an event that came again makes a sum smaller, the sum starts again at the time of that
//! batch, and its value is then what was counted after that start, by the position of the log, as
//! OpenTelemetry means a reset of a cumulative sum ([`Starts`]). A series that a batch no longer
//! holds is not ended or corrected, and a backend keeps its last value.
//!
//! - The counters of tokens count the tokens of each request that this build reads by their
//!   class, the input with the reads of the cache and the writes to it counted in, as the spans
//!   do. The counter of cost counts the cost of each request that the price table prices, in
//!   micro-dollars. A counter counts only strictly positive amounts: a request with none of a
//!   class adds nothing to the counter of that class, and makes no series of it.
//! - The histogram of the duration of requests takes the model time of each request as the
//!   projection of time gives it, and leaves out a request whose model time is nothing, which that
//!   projection gives where it knows none. The histogram of the time to the first token takes each
//!   time that a source reported. The histogram of the duration of tool calls takes each call that
//!   ended, as the projection of time pairs it, from the time of its event to the time of the
//!   event of its end: the duration of its span.
//!
//! The metrics are never sampled: they hold every run.

use std::collections::BTreeMap;

use hive_core::id::SessionId;
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::cost::Point as At;
use uuid::Uuid;

use super::conventions::{DURATION_BOUNDS, MODALITY_UNKNOWN, hive, key, metric, operation};
use super::follow::{Seen, later};
use super::spans::{Value, in_seconds};

/// The attributes of one series: the operation, the provider, the models, the harness, and for
/// tool calls the tool.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Series {
    /// The operation: `chat` or `execute_tool`.
    pub operation: &'static str,
    /// The provider of the model, where the harness gives one.
    pub provider: Option<&'static str>,
    /// The model that a request asked for where that is known, else the model that answered, as
    /// the span of the request names it, the first time that the request was counted.
    pub request_model: Option<String>,
    /// The model that answered, for a request.
    pub model: Option<String>,
    /// The harness, empty where the tree does not hold the start of the session.
    pub harness: String,
    /// The tool, for a call.
    pub tool: Option<String>,
}

impl Series {
    /// The attributes of the series, in the keys of the conventions.
    pub fn attributes(&self) -> BTreeMap<&'static str, Value> {
        let mut attributes = BTreeMap::new();
        attributes.insert(key::OPERATION_NAME, Value::Text(self.operation.to_owned()));
        if let Some(provider) = self.provider {
            attributes.insert(key::PROVIDER_NAME, Value::Text(provider.to_owned()));
        }
        if let Some(model) = &self.request_model {
            attributes.insert(key::REQUEST_MODEL, Value::Text(model.clone()));
        }
        if let Some(model) = &self.model {
            attributes.insert(key::RESPONSE_MODEL, Value::Text(model.clone()));
        }
        if !self.harness.is_empty() {
            attributes.insert(hive::HARNESS, Value::Text(self.harness.clone()));
        }
        if let Some(tool) = &self.tool {
            attributes.insert(key::TOOL_NAME, Value::Text(tool.clone()));
        }
        attributes
    }
}

/// A histogram, with the bounds of [`super::conventions::DURATION_BOUNDS`].
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Histogram {
    /// The count in each bucket: one more than there are bounds.
    pub buckets: Vec<u64>,
    /// The count of all.
    pub count: u64,
    /// The sum of all, in seconds.
    pub sum: f64,
    /// The least, where there is one.
    pub min: Option<f64>,
    /// The greatest, where there is one.
    pub max: Option<f64>,
}

/// The value of one series of one metric.
#[derive(Clone, PartialEq, Debug)]
pub enum Point {
    /// A sum that only grows.
    Sum(u64),
    /// A histogram.
    Histogram(Histogram),
}

/// One metric, with its series.
#[derive(Clone, PartialEq, Debug)]
pub struct Metric {
    /// Its name, which [`super::conventions::metric`] names.
    pub name: &'static str,
    /// Its unit: `s`, `{token}` or `{microdollar}`.
    pub unit: &'static str,
    /// Its value in each series.
    pub series: BTreeMap<Series, Point>,
}

/// The unit of a duration.
const SECONDS: &str = "s";
/// The unit of a count of tokens.
const TOKENS: &str = "{token}";
/// The unit of an amount of money.
const MICRODOLLARS: &str = "{microdollar}";

/// The metrics that the export sends, each with its unit, in the order of a batch.
const METRICS: [(&str, &str); 8] = [
    (metric::INPUT_TOKENS, TOKENS),
    (metric::OUTPUT_TOKENS, TOKENS),
    (metric::CACHE_READ_TOKENS, TOKENS),
    (metric::CACHE_WRITE_TOKENS, TOKENS),
    (metric::COST, MICRODOLLARS),
    (metric::INFERENCE_DURATION, SECONDS),
    (metric::TIME_TO_FIRST_CHUNK, SECONDS),
    (metric::TOOL_DURATION, SECONDS),
];

impl Metric {
    /// The attributes of a series of the metric, in the keys of the conventions: those of the
    /// series, and on a counter of tokens the modality, which Hive does not know.
    pub fn attributes(&self, series: &Series) -> BTreeMap<&'static str, Value> {
        let mut attributes = series.attributes();
        if self.unit == TOKENS {
            attributes.insert(
                key::TOKEN_MODALITY,
                Value::Text(MODALITY_UNKNOWN.to_owned()),
            );
        }
        attributes
    }

    /// Whether the metric is a sum that only grows, and not a histogram.
    pub fn is_sum(&self) -> bool {
        self.unit != SECONDS
    }
}

/// The sums of a batch as they are made, by the name of each metric.
#[derive(Default)]
struct Sums(BTreeMap<&'static str, BTreeMap<Series, Point>>);

impl Sums {
    /// Adds an amount to a counter, where it is strictly positive.
    fn count(&mut self, name: &'static str, series: &Series, amount: u64) {
        if amount == 0 {
            return;
        }
        let point = self
            .0
            .entry(name)
            .or_default()
            .entry(series.clone())
            .or_insert(Point::Sum(0));
        if let Point::Sum(sum) = point {
            *sum = sum.saturating_add(amount);
        }
    }

    /// Adds a value in seconds to a histogram.
    fn time(&mut self, name: &'static str, series: &Series, duration: Duration) {
        let point = self
            .0
            .entry(name)
            .or_default()
            .entry(series.clone())
            .or_insert_with(|| Point::Histogram(Histogram::default()));
        if let Point::Histogram(histogram) = point {
            record(histogram, in_seconds(duration));
        }
    }
}

/// What the export fixes of the series of each session and of each request the first time that a
/// batch counts them, so that a series never moves and a sum never counts a request twice.
///
/// The steps of a session count once the tree holds the start of the session, under its harness
/// and its provider; or once the bound `late` passed since a batch first found a step of it to
/// count, under a series with no harness and no provider, where they stay when the start comes
/// later. A request counts under the model that it asked for as that stood the first time that it
/// was counted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fixed {
    /// How long the steps of a session wait for its start.
    late: Duration,
    /// The harness of each session whose steps count: empty where its start did not come within
    /// the bound.
    harnesses: BTreeMap<SessionId, String>,
    /// When a batch first found a step to count of each session whose start the tree does not hold,
    /// by the clock of the daemon.
    waiting: BTreeMap<SessionId, Timestamp>,
    /// The model that each counted request asked for, as it stood the first time it was counted.
    asked: BTreeMap<Uuid, Option<String>>,
}

impl Fixed {
    /// Nothing fixed yet: the steps of a session wait for its start for `late`.
    pub fn new(late: Duration) -> Self {
        Self {
            late,
            harnesses: BTreeMap::new(),
            waiting: BTreeMap::new(),
            asked: BTreeMap::new(),
        }
    }

    /// The harness of a session whose steps count at `now`, fixed the first time; `None` while
    /// they wait for the start of the session.
    fn harness(&mut self, seen: &Seen, session: SessionId, now: Timestamp) -> Option<String> {
        if let Some(harness) = self.harnesses.get(&session) {
            return Some(harness.clone());
        }
        let started = seen
            .tree
            .placements(session)
            .first()
            .map(|(_, placement)| placement.harness().as_str().to_owned());
        let harness = match started {
            Some(harness) => harness,
            None => {
                let first = *self.waiting.entry(session).or_insert(now);
                if later(first, self.late) > now {
                    return None;
                }
                String::new()
            }
        };
        self.waiting.remove(&session);
        self.harnesses.insert(session, harness.clone());
        Some(harness)
    }

    /// The model that a request asked for, fixed the first time that it is counted.
    fn asked(&mut self, request: Uuid, now: impl FnOnce() -> Option<String>) -> Option<String> {
        self.asked.entry(request).or_insert_with(now).clone()
    }

    /// Takes each time at which a batch first found the steps of a session waiting as `now` where
    /// it stands later, as after a clock that went back, so they wait for the bound at most.
    pub fn clamp(&mut self, now: Timestamp) {
        for first in self.waiting.values_mut() {
            *first = (*first).min(now);
        }
    }
}

/// The metrics at `now`, summed from `since`, each step under the series that `fixed` fixed for
/// it, and none of a session whose steps wait for its start.
pub fn measure(seen: &Seen, since: Timestamp, now: Timestamp, fixed: &mut Fixed) -> Vec<Metric> {
    let within = |at: Timestamp| since <= at && at <= now;
    let mut sums = Sums::default();
    for (session, chain) in seen.cost.chains() {
        if !chain.requests.keys().any(|point| within(point.0)) {
            continue;
        }
        let Some(harness) = fixed.harness(seen, *session, now) else {
            continue;
        };
        let provider = super::conventions::provider(&harness);
        let track = seen.time.track(*session);
        for (point, request) in &chain.requests {
            if !within(point.0) {
                continue;
            }
            let answered = request
                .model
                .as_ref()
                .map(|model| model.reported().into_owned());
            let request_model = fixed.asked(point.1, || {
                seen.cost
                    .asked(point.1)
                    .map(|model| model.reported().into_owned())
                    .or_else(|| answered.clone())
            });
            let series = Series {
                operation: operation::CHAT,
                provider,
                request_model,
                model: answered,
                harness: harness.clone(),
                tool: None,
            };
            let tokens = &request.tokens;
            let written: u64 = tokens
                .cache_write
                .iter()
                .map(|write| write.tokens.get())
                .sum();
            let input = u64::try_from(tokens.prompt()).unwrap_or(u64::MAX);
            sums.count(metric::INPUT_TOKENS, &series, input);
            sums.count(metric::OUTPUT_TOKENS, &series, tokens.output.get());
            sums.count(metric::CACHE_READ_TOKENS, &series, tokens.cache_read.get());
            sums.count(metric::CACHE_WRITE_TOKENS, &series, written);
            if let Ok(money) = &request.cost {
                sums.count(metric::COST, &series, money.micros());
            }
            let model_time = track
                .and_then(|track| track.requests.get(point))
                .map_or(Duration::ZERO, |timed| timed.model);
            if model_time > Duration::ZERO {
                sums.time(metric::INFERENCE_DURATION, &series, model_time);
            }
            if let Some(first) = seen.steps.first_token(point.1) {
                sums.time(metric::TIME_TO_FIRST_CHUNK, &series, first);
            }
        }
    }
    for session in seen.steps.sessions() {
        let Some(track) = seen.time.track(session) else {
            continue;
        };
        let ended = |(end, call): (&At, &At)| within(end.0) && track.calls.contains_key(call);
        if !track.pairs.iter().any(ended) {
            continue;
        }
        let Some(harness) = fixed.harness(seen, session, now) else {
            continue;
        };
        for (end, call) in &track.pairs {
            if !within(end.0) {
                continue;
            }
            let Some(called) = track.calls.get(call) else {
                continue;
            };
            let series = Series {
                operation: operation::EXECUTE_TOOL,
                provider: None,
                request_model: None,
                model: None,
                harness: harness.clone(),
                tool: Some(called.tool.reported().into_owned()),
            };
            sums.time(metric::TOOL_DURATION, &series, call_time(*call, *end));
        }
    }
    let Sums(mut sums) = sums;
    METRICS
        .iter()
        .filter_map(|(name, unit)| {
            sums.remove(name)
                .map(|series| Metric { name, unit, series })
        })
        .collect()
}

/// The duration of a tool call that ended: from the time of its event to the time of the event of
/// its end, as its span takes it, so the span and the histogram give one duration.
fn call_time(call: At, end: At) -> Duration {
    end.0.since(call.0).unwrap_or(Duration::ZERO)
}

/// The metrics at `now`, summed from `since`, of a batch that waits for no start of a session:
/// every session counts at once.
#[cfg(test)]
pub(crate) fn at_once(seen: &Seen, since: Timestamp, now: Timestamp) -> Vec<Metric> {
    measure(seen, since, now, &mut Fixed::new(Duration::ZERO))
}

/// Adds one value in seconds to a histogram: to the first bucket whose bound it does not pass,
/// or to the last, which has none.
pub fn record(histogram: &mut Histogram, seconds: f64) {
    if histogram.buckets.len() != DURATION_BOUNDS.len() + 1 {
        histogram.buckets = vec![0; DURATION_BOUNDS.len() + 1];
    }
    let bucket = DURATION_BOUNDS
        .iter()
        .position(|bound| seconds <= *bound)
        .unwrap_or(DURATION_BOUNDS.len());
    histogram.buckets[bucket] += 1;
    histogram.count += 1;
    histogram.sum += seconds;
    histogram.min = Some(histogram.min.map_or(seconds, |min| min.min(seconds)));
    histogram.max = Some(histogram.max.map_or(seconds, |max| max.max(seconds)));
}

/// Where each series of each metric starts its sum: at the switch-on, or at the time of the batch
/// in which its sum last fell. The export takes the metrics of each batch before it sends them, and
/// sends what [`Starts::take`] gives, with the start of each series.
#[derive(Clone, PartialEq, Debug)]
pub struct Starts {
    /// The switch-on.
    since: Timestamp,
    /// What is kept of each series of each metric, by the name of the metric. A series that a
    /// later batch does not hold is kept, so that a sum that comes back smaller starts again.
    last: BTreeMap<(&'static str, Series), Start>,
}

/// What is kept of one series.
#[derive(Clone, PartialEq, Debug)]
struct Start {
    /// The time from which it sums.
    at: Timestamp,
    /// What was counted up to that time, which its value leaves out.
    before: Point,
    /// Its value as the last batch counted it, from the switch-on.
    last: Point,
}

impl Starts {
    /// The starts of the export switched on at `since`, before its first batch.
    pub fn new(since: Timestamp) -> Self {
        Self {
            since,
            last: BTreeMap::new(),
        }
    }

    /// Takes the metrics of a batch at `at`, as counted from the switch-on, and gives them as the
    /// batch sends them: each series from its start. A series whose value is smaller than in the
    /// batch before starts again at `at`, and its value is then what was counted after that start,
    /// by the position of the log: nothing in the batch at which it fell, and what the log brings
    /// after. Every other series keeps its start.
    pub fn take(&mut self, metrics: &[Metric], at: Timestamp) -> Vec<Metric> {
        metrics
            .iter()
            .map(|metric| Metric {
                name: metric.name,
                unit: metric.unit,
                series: metric
                    .series
                    .iter()
                    .map(|(series, point)| {
                        let key = (metric.name, series.clone());
                        let start = match self.last.get(&key) {
                            Some(start) if !fell(&start.last, point) => Start {
                                last: point.clone(),
                                ..start.clone()
                            },
                            Some(_) => Start {
                                at,
                                before: point.clone(),
                                last: point.clone(),
                            },
                            None => Start {
                                at: self.since,
                                before: nothing(point),
                                last: point.clone(),
                            },
                        };
                        let sent = less(point, &start.before);
                        self.last.insert(key, start);
                        (series.clone(), sent)
                    })
                    .collect(),
            })
            .collect()
    }

    /// The time from which a series of a metric sums, as the last batch taken leaves it.
    pub fn start(&self, metric: &Metric, series: &Series) -> Timestamp {
        self.last
            .get(&(metric.name, series.clone()))
            .map_or(self.since, |start| start.at)
    }
}

/// A value of the form of `point` that counts nothing.
fn nothing(point: &Point) -> Point {
    match point {
        Point::Sum(_) => Point::Sum(0),
        Point::Histogram(_) => Point::Histogram(Histogram::default()),
    }
}

/// A value less what was counted before its start: a sum less a sum, and a histogram less a
/// histogram, bucket by bucket. The least and the greatest of a histogram are known only where
/// nothing is left out, and are none otherwise.
fn less(point: &Point, before: &Point) -> Point {
    match (point, before) {
        (Point::Sum(sum), Point::Sum(before)) => Point::Sum(sum.saturating_sub(*before)),
        (Point::Histogram(histogram), Point::Histogram(before)) if before.count > 0 => {
            let buckets = histogram
                .buckets
                .iter()
                .enumerate()
                .map(|(at, count)| {
                    count.saturating_sub(before.buckets.get(at).copied().unwrap_or(0))
                })
                .collect();
            Point::Histogram(Histogram {
                buckets,
                count: histogram.count.saturating_sub(before.count),
                sum: (histogram.sum - before.sum).max(0.0),
                min: None,
                max: None,
            })
        }
        _ => point.clone(),
    }
}

/// Whether a value is smaller than the value before it, in any of its parts.
fn fell(before: &Point, now: &Point) -> bool {
    match (before, now) {
        (Point::Sum(before), Point::Sum(now)) => now < before,
        (Point::Histogram(before), Point::Histogram(now)) => {
            now.count < before.count
                || now.sum < before.sum
                || before
                    .buckets
                    .iter()
                    .zip(&now.buckets)
                    .any(|(before, now)| now < before)
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::Source;
    use hive_core::event::tool::ToolOutcome;
    use hive_store::projections::time::Track;

    use super::super::conventions::{CONTENT_KEYS, named};
    use super::super::spans::sample::{Log, Named, Said, golden_logs, seconds, seen, time, tokens};
    use super::super::spans::{Of, trace};
    use super::*;

    /// The file of the rules that these tests hold.
    const FILE: &str = "crates/hive-api/src/export/measures.rs";

    /// The metric of a name, where the batch holds it.
    fn metric_of<'a>(metrics: &'a [Metric], name: &str) -> Option<&'a Metric> {
        metrics.iter().find(|metric| metric.name == name)
    }

    /// The sum over every series of a counter.
    fn total(metrics: &[Metric], name: &str) -> u128 {
        metric_of(metrics, name).map_or(0, |metric| {
            metric
                .series
                .values()
                .map(|point| match point {
                    Point::Sum(sum) => u128::from(*sum),
                    Point::Histogram(_) => panic!("{name} is a counter"),
                })
                .sum()
        })
    }

    /// The count and the sum in milliseconds over every series of a histogram.
    fn timed(metrics: &[Metric], name: &str) -> (u64, u128) {
        metric_of(metrics, name).map_or((0, 0), |metric| {
            let (count, sum) = metric
                .series
                .values()
                .fold((0, 0.0), |(count, sum), point| match point {
                    Point::Histogram(histogram) => (count + histogram.count, sum + histogram.sum),
                    Point::Sum(_) => panic!("{name} is a histogram"),
                });
            (count, (sum * 1000.0).round() as u128)
        })
    }

    #[test]
    fn a_histogram_counts_each_value_in_its_bucket() {
        let mut histogram = Histogram::default();
        for seconds in [0.0, 0.01, 0.011, 0.5, 81.92, 100.0] {
            record(&mut histogram, seconds);
        }
        let mut buckets = vec![0; DURATION_BOUNDS.len() + 1];
        buckets[0] = 2; // 0 and 0.01: a bound holds the values up to it, itself among them.
        buckets[1] = 1; // 0.011
        buckets[6] = 1; // 0.5, up to 0.64
        buckets[13] = 1; // 81.92, the last bound
        buckets[14] = 1; // 100, past every bound
        assert_eq!(histogram.buckets, buckets, "record in {FILE}");
        assert_eq!(histogram.count, 6);
        assert!((histogram.sum - 182.441).abs() < 1e-9);
        assert_eq!(histogram.min, Some(0.0));
        assert_eq!(histogram.max, Some(100.0));
    }

    /// A counter of one series, of a sum.
    fn counter(series: &Series, sum: u64) -> Metric {
        Metric {
            name: metric::OUTPUT_TOKENS,
            unit: TOKENS,
            series: BTreeMap::from([(series.clone(), Point::Sum(sum))]),
        }
    }

    #[test]
    fn a_sum_that_falls_starts_again_at_the_time_of_its_batch() {
        let series = Series {
            operation: operation::CHAT,
            provider: Some("anthropic"),
            request_model: Some("opus-5.5".to_owned()),
            model: Some("opus-5.5".to_owned()),
            harness: "claude-code".to_owned(),
            tool: None,
        };
        let since = time(0);
        let mut starts = Starts::new(since);
        let start_of = |starts: &Starts, sum| starts.start(&counter(&series, sum), &series);
        assert_eq!(
            start_of(&starts, 0),
            since,
            "a series sums from the switch-on: Starts in {FILE}"
        );
        starts.take(&[counter(&series, 10)], time(60));
        assert_eq!(start_of(&starts, 10), since);
        starts.take(&[counter(&series, 15)], time(120));
        assert_eq!(
            start_of(&starts, 15),
            since,
            "a sum that grows keeps its start"
        );
        starts.take(&[counter(&series, 7)], time(180));
        assert_eq!(
            start_of(&starts, 7),
            time(180),
            "a sum that falls starts again at its batch"
        );
        starts.take(&[counter(&series, 9)], time(240));
        assert_eq!(start_of(&starts, 9), time(180));
        // A batch without the series, and one where it comes back smaller.
        starts.take(&[], time(300));
        starts.take(&[counter(&series, 3)], time(360));
        assert_eq!(start_of(&starts, 3), time(360));
        // A histogram that loses a value starts again.
        let mut more = Histogram::default();
        record(&mut more, 1.0);
        record(&mut more, 2.0);
        let mut fewer = Histogram::default();
        record(&mut fewer, 1.0);
        let histogram = |histogram: &Histogram| Metric {
            name: metric::INFERENCE_DURATION,
            unit: SECONDS,
            series: BTreeMap::from([(series.clone(), Point::Histogram(histogram.clone()))]),
        };
        starts.take(&[histogram(&more)], time(400));
        starts.take(&[histogram(&fewer)], time(460));
        assert_eq!(starts.start(&histogram(&fewer), &series), time(460));
        // An event that comes again with fewer tokens makes the sum of the projections fall.
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        log.request_of(10, root, ("opus-5.5", tokens(0, 100, 0, 0)), Some("req_1"));
        let first = at_once(&seen(&log.texts), since, time(60));
        let mut starts = Starts::new(since);
        starts.take(&first, time(60));
        let again = log.texts[log.texts.len() - 1].replace("\"output\":100", "\"output\":10");
        log.texts.push(again);
        let second = at_once(&seen(&log.texts), since, time(120));
        assert_eq!(
            total(&second, metric::OUTPUT_TOKENS),
            10,
            "the later text stands"
        );
        starts.take(&second, time(120));
        let output = metric_of(&second, metric::OUTPUT_TOKENS).expect("a counter of output");
        let series = output.series.keys().next().expect("a series");
        assert_eq!(starts.start(output, series), time(120));
    }

    #[test]
    fn only_strictly_positive_contributions_are_counted() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        // A request at the time of the start of its session, which takes no model time, with
        // output alone; and one of a model that the price table does not price.
        log.request_of(0, root, ("opus-5.5", tokens(0, 40, 0, 0)), None);
        log.request_of(5, root, ("no-such-model", tokens(7, 0, 0, 0)), None);
        let metrics = at_once(&seen(&log.texts), time(0), time(60));
        assert_eq!(
            total(&metrics, metric::OUTPUT_TOKENS),
            40,
            "measure in {FILE}"
        );
        assert_eq!(total(&metrics, metric::INPUT_TOKENS), 7);
        for nothing in [metric::CACHE_READ_TOKENS, metric::CACHE_WRITE_TOKENS] {
            assert!(
                metric_of(&metrics, nothing).is_none(),
                "no request read or wrote the cache, so {nothing} has no series"
            );
        }
        let output = metric_of(&metrics, metric::OUTPUT_TOKENS).expect("a counter");
        assert_eq!(
            output.series.len(),
            1,
            "the request with no output makes no series of output"
        );
        let cost = metric_of(&metrics, metric::COST).expect("a counter of cost");
        assert_eq!(
            cost.series
                .keys()
                .map(|series| series.model.as_deref())
                .collect::<Vec<_>>(),
            [Some("opus-5.5")],
            "a request that the table does not price adds nothing to the cost"
        );
        assert_eq!(total(&metrics, metric::COST), 40 * 25);
        assert_eq!(
            timed(&metrics, metric::INFERENCE_DURATION),
            (1, 5000),
            "a request whose model time is nothing is left out of the histogram"
        );
    }

    #[test]
    fn a_metric_sums_the_steps_from_the_switch_on_to_its_batch() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        for second in [10, 20, 30] {
            log.request_of(second, root, ("opus-5.5", tokens(0, 1, 0, 0)), None);
        }
        log.called(21, root, Some("toolu_1"), "Read");
        let end = log.finished(24, root, Some("toolu_1"), "Read", ToolOutcome::Ok);
        log.call_reported(25, Source::Telemetry, root, end, (None, Some(2)));
        let seen = seen(&log.texts);
        let metrics = at_once(&seen, time(20), time(29));
        assert_eq!(
            total(&metrics, metric::OUTPUT_TOKENS),
            1,
            "a request counts from the switch-on, its time included, to the time of the batch: measure in {FILE}"
        );
        assert_eq!(
            timed(&metrics, metric::TOOL_DURATION),
            (1, 3000),
            "a call takes the time from its event to the event of its end, as its span does"
        );
        let tool = metric_of(&metrics, metric::TOOL_DURATION).expect("a histogram");
        let series = tool.series.keys().next().expect("a series");
        assert_eq!(series.tool.as_deref(), Some("Read"));
        assert_eq!(series.operation, operation::EXECUTE_TOOL);
        assert_eq!(series.harness, "claude-code");
        assert!(!tool.is_sum());
        let attributes = tool.attributes(series);
        assert_eq!(
            attributes.get(key::TOOL_NAME),
            Some(&Value::Text("Read".to_owned()))
        );
        assert_eq!(attributes.get(key::TOKEN_MODALITY), None);
        let output = metric_of(&metrics, metric::OUTPUT_TOKENS).expect("a counter");
        let series = output.series.keys().next().expect("a series");
        assert_eq!(
            output.attributes(series).get(key::TOKEN_MODALITY),
            Some(&Value::Text("unknown".to_owned())),
            "a counter of tokens says that the modality is not known"
        );
        assert!(output.is_sum());
        assert!(at_once(&seen, time(31), time(40)).is_empty());
    }

    /// The sums of the projections of time over every session that a step names: the requests
    /// with model time and the milliseconds of it, and the calls that ended and the milliseconds
    /// from each to its end, as their spans take them.
    fn time_sums(seen: &Seen) -> ((u64, u128), (u64, u128)) {
        let mut sums = ((0, 0), (0, 0));
        for session in seen.steps.sessions() {
            let Some(track): Option<&Track> = seen.time.track(session) else {
                continue;
            };
            for spent in track.spent.values() {
                sums.0.1 += spent.model;
            }
            for (end, call) in &track.pairs {
                sums.1.1 += u128::from(end.0.since(call.0).map_or(0, Duration::as_millis));
            }
            let timed = track
                .requests
                .values()
                .filter(|request| request.model > Duration::ZERO)
                .count();
            sums.0.0 += timed as u64;
            sums.1.0 += track.pairs.len() as u64;
        }
        sums
    }

    /// A replay over every golden log of the kit: the counters of the metrics equal the sums of
    /// the projection of cost, and the histograms of duration the sums of the projection of time.
    #[test]
    fn the_metrics_of_each_sample_equal_the_sums_of_cost_and_time() {
        for (name, texts) in golden_logs() {
            let seen = seen(&texts);
            let metrics = at_once(&seen, Timestamp::MIN, Timestamp::MAX);
            let mut amounts = (0_u128, 0_u128, 0_u128, 0_u128, 0_u128);
            for (_, chain) in seen.cost.chains() {
                for sums in chain.parts.values() {
                    let tokens = &sums.amounts.tokens;
                    let written: u128 = tokens.cache_write.values().sum();
                    amounts.0 += tokens.input + tokens.cache_read + written;
                    amounts.1 += tokens.output;
                    amounts.2 += tokens.cache_read;
                    amounts.3 += written;
                    amounts.4 += sums.amounts.money;
                }
            }
            let counted = (
                total(&metrics, metric::INPUT_TOKENS),
                total(&metrics, metric::OUTPUT_TOKENS),
                total(&metrics, metric::CACHE_READ_TOKENS),
                total(&metrics, metric::CACHE_WRITE_TOKENS),
                total(&metrics, metric::COST),
            );
            assert_eq!(
                counted, amounts,
                "the counters of {name} are the sums of cost: {FILE}"
            );
            let (model, tools) = time_sums(&seen);
            assert_eq!(
                timed(&metrics, metric::INFERENCE_DURATION),
                model,
                "the durations of the requests of {name} are the model time of the projection of time"
            );
            assert_eq!(
                timed(&metrics, metric::TOOL_DURATION),
                tools,
                "the durations of the calls of {name} are the times from each call to its end, as their spans take them"
            );
            let reported = seen
                .cost
                .chains()
                .flat_map(|(_, chain)| chain.requests.keys())
                .filter(|point| seen.steps.first_token(point.1).is_some())
                .count();
            assert_eq!(
                timed(&metrics, metric::TIME_TO_FIRST_CHUNK).0,
                reported as u64,
                "every request of {name} whose first token a source reported is counted once"
            );
        }
    }

    /// A replay over every golden log of the kit: every key that a span or a metric of it writes
    /// is a key that the conventions name, and no key of content.
    #[test]
    fn every_key_written_is_a_key_of_the_conventions_or_of_hive() {
        let mut written = std::collections::BTreeSet::new();
        for (name, texts) in golden_logs() {
            let seen = seen(&texts);
            let names = Named::default();
            for run in seen.tree.runs() {
                let Some(trace) = trace(run.id, &seen, &names) else {
                    continue;
                };
                for span in &trace.spans {
                    written.extend(span.attributes.keys().copied());
                }
            }
            for metric in at_once(&seen, Timestamp::MIN, Timestamp::MAX) {
                for series in metric.series.keys() {
                    written.extend(metric.attributes(series).keys().copied());
                }
            }
            assert!(!written.is_empty(), "{name} gives keys");
        }
        for key in &written {
            assert!(named(key), "{key} is a key of the table of conventions.rs");
            assert!(!CONTENT_KEYS.contains(key), "{key} is no key of content");
            assert!(
                super::super::privacy::allowed(key),
                "{key} is allowed by privacy.rs"
            );
        }
        // The samples reach the keys of every kind of span and metric.
        for key in [
            key::OPERATION_NAME,
            key::INPUT_TOKENS,
            key::TOOL_NAME,
            key::TOKEN_MODALITY,
            hive::SESSION_ID,
            hive::RUN_ID,
            hive::AGENT_ID,
        ] {
            assert!(written.contains(key), "the samples write {key}");
        }
    }

    /// The value of each series of a counter as a backend that keeps the last point of each series
    /// holds it after some batches.
    fn kept_after(batches: &[&[Metric]], name: &str) -> BTreeMap<Series, u64> {
        let mut kept = BTreeMap::new();
        for metrics in batches {
            for (series, point) in metric_of(metrics, name).into_iter().flat_map(|m| &m.series) {
                if let Point::Sum(sum) = point {
                    kept.insert(series.clone(), *sum);
                }
            }
        }
        kept
    }

    /// A log of a run and its root agent, whose one request at second 10 names a session whose
    /// start the log does not hold yet.
    fn before_its_start() -> (Log, super::super::spans::sample::Place) {
        use hive_core::spine::Hosting;
        let mut log = Log::new();
        let root = log.place(1);
        log.run(0, root.run, "one");
        let agent = root.agent.expect("an agent");
        log.agent(0, (root.run, agent), None, "root", Hosting::OwnSession);
        log.request_of(10, root, ("opus-5.5", tokens(100, 0, 0, 0)), None);
        (log, root)
    }

    /// Review h2, proof 2, turned to the fix (D10): a request whose session starts after it waits
    /// for the start, within the bound, and then counts once, under the series of the harness.
    #[test]
    fn a_request_counts_once_when_the_start_of_its_session_comes_late() {
        let (mut log, root) = before_its_start();
        let mut fixed = Fixed::new(seconds(60));
        let early = measure(&seen(&log.texts), time(0), time(60), &mut fixed);
        assert!(
            metric_of(&early, metric::INPUT_TOKENS).is_none(),
            "the request waits for the start of its session: Fixed in {FILE}"
        );
        log.session(5, root);
        let late = measure(&seen(&log.texts), time(0), time(120), &mut fixed);
        let kept = kept_after(&[&early, &late], metric::INPUT_TOKENS);
        assert_eq!(
            kept.values().sum::<u64>(),
            100,
            "the series a backend holds after both batches: {kept:?}"
        );
        let series = kept.keys().next().expect("a series");
        assert_eq!(series.harness, "claude-code");
        assert_eq!(series.provider, Some("anthropic"));
    }

    /// D10, past the bound: the steps of a session whose start did not come within it count under a
    /// series with no harness and no provider, and stay there when the start comes after.
    #[test]
    fn past_the_bound_a_session_without_its_start_counts_under_no_harness_and_stays_there() {
        let (mut log, root) = before_its_start();
        let mut fixed = Fixed::new(seconds(60));
        let first = measure(&seen(&log.texts), time(0), time(60), &mut fixed);
        assert!(metric_of(&first, metric::INPUT_TOKENS).is_none());
        let second = measure(&seen(&log.texts), time(0), time(119), &mut fixed);
        assert!(
            metric_of(&second, metric::INPUT_TOKENS).is_none(),
            "within the bound"
        );
        let third = measure(&seen(&log.texts), time(0), time(120), &mut fixed);
        assert_eq!(
            total(&third, metric::INPUT_TOKENS),
            100,
            "the bound passed: the request counts: Fixed in {FILE}"
        );
        log.session(5, root);
        let fourth = measure(&seen(&log.texts), time(0), time(180), &mut fixed);
        let kept = kept_after(&[&first, &second, &third, &fourth], metric::INPUT_TOKENS);
        assert_eq!(kept.len(), 1, "one series, which never moves: {kept:?}");
        assert_eq!(kept.values().sum::<u64>(), 100);
        let series = kept.keys().next().expect("a series");
        assert_eq!(series.harness, "", "no harness");
        assert_eq!(series.provider, None, "and no provider");
    }

    /// D12: a series of requests names the model that each request asked for, as its span does,
    /// and keeps the model of a request once it counted it, though a report of another comes after.
    #[test]
    fn a_series_of_requests_names_the_model_asked_for_and_keeps_it() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let first = log.request_of(10, root, ("opus-5.5", tokens(100, 0, 0, 0)), None);
        let said = Said {
            asked: Some("opus-latest"),
            ..Said::default()
        };
        log.request_said(11, Source::Telemetry, root, first, &said);
        let second = log.request_of(20, root, ("opus-5.5", tokens(50, 0, 0, 0)), None);
        let mut fixed = Fixed::new(seconds(60));
        let early = measure(&seen(&log.texts), time(0), time(60), &mut fixed);
        let input = metric_of(&early, metric::INPUT_TOKENS).expect("a counter of input");
        let models: BTreeMap<Option<&str>, u64> = input
            .series
            .iter()
            .map(|(series, point)| match point {
                Point::Sum(sum) => (series.request_model.as_deref(), *sum),
                Point::Histogram(_) => panic!("a counter"),
            })
            .collect();
        assert_eq!(
            models,
            BTreeMap::from([(Some("opus-latest"), 100), (Some("opus-5.5"), 50)]),
            "the model asked for, else the model that answered: measure in {FILE}"
        );
        let asked = input
            .series
            .keys()
            .find(|series| series.request_model.as_deref() == Some("opus-latest"))
            .expect("the series of the model asked for");
        assert_eq!(
            input.attributes(asked).get(key::REQUEST_MODEL),
            Some(&Value::Text("opus-latest".to_owned()))
        );
        assert_eq!(
            input.attributes(asked).get(key::RESPONSE_MODEL),
            Some(&Value::Text("opus-5.5".to_owned()))
        );
        log.request_said(70, Source::Telemetry, root, second, &said);
        let later = measure(&seen(&log.texts), time(0), time(120), &mut fixed);
        let kept = kept_after(&[&early, &later], metric::INPUT_TOKENS);
        assert_eq!(kept.len(), 2, "no series moved: {kept:?}");
        assert_eq!(kept.values().sum::<u64>(), 150);
    }

    /// Review h2, proof 3, turned to the fix (D11): the conventions say that
    /// `gen_ai.execute_tool.duration` SHOULD equal the duration of the `execute_tool` span that
    /// goes out beside it. The span and the histogram take the times of the events, though a source
    /// reported another duration of the call.
    #[test]
    fn the_duration_of_a_call_is_the_same_on_its_span_and_in_its_metric() {
        let mut log = Log::new();
        let root = log.place(1);
        log.opened(0, root);
        let call = log.called(21, root, Some("toolu_1"), "Read");
        let end = log.finished(24, root, Some("toolu_1"), "Read", ToolOutcome::Ok);
        log.call_reported(25, Source::Telemetry, root, end, (None, Some(2)));
        let seen = seen(&log.texts);
        let metrics = at_once(&seen, time(0), time(60));
        let (_, metric_millis) = timed(&metrics, metric::TOOL_DURATION);
        let built = trace(root.run, &seen, &Named::default()).expect("a trace");
        let span = built
            .spans
            .iter()
            .find(|span| span.of == Of::Call(call.1))
            .expect("the span of the call");
        let span_millis = span.end.since(span.start).expect("a duration").as_millis();
        assert_eq!(
            u128::from(span_millis),
            metric_millis,
            "the span of the call and the histogram of its duration: call_time in {FILE}"
        );
        assert_eq!(metric_millis, 3000);
    }

    /// D14: a sum that falls starts again at the time of its batch, and its value is then what was
    /// counted after that start: nothing at that batch, and what comes after. A histogram the same.
    #[test]
    fn a_sum_that_falls_sends_what_was_counted_after_its_new_start() {
        let series = Series {
            operation: operation::CHAT,
            provider: Some("anthropic"),
            request_model: Some("opus-5.5".to_owned()),
            model: Some("opus-5.5".to_owned()),
            harness: "claude-code".to_owned(),
            tool: None,
        };
        let sent = |metrics: &[Metric]| match metrics[0].series.get(&series) {
            Some(Point::Sum(sum)) => *sum,
            other => panic!("a sum: {other:?}"),
        };
        let since = time(0);
        let mut starts = Starts::new(since);
        assert_eq!(sent(&starts.take(&[counter(&series, 10)], time(60))), 10);
        assert_eq!(sent(&starts.take(&[counter(&series, 15)], time(120))), 15);
        assert_eq!(
            sent(&starts.take(&[counter(&series, 7)], time(180))),
            0,
            "the sum fell: nothing was counted after its new start: Starts::take in {FILE}"
        );
        assert_eq!(
            sent(&starts.take(&[counter(&series, 9)], time(240))),
            2,
            "what was counted after the new start"
        );
        assert_eq!(starts.start(&counter(&series, 9), &series), time(180));
        let mut more = Histogram::default();
        record(&mut more, 1.0);
        record(&mut more, 2.0);
        let mut fewer = Histogram::default();
        record(&mut fewer, 1.0);
        let mut again = fewer.clone();
        record(&mut again, 4.0);
        let histogram = |histogram: &Histogram| Metric {
            name: metric::INFERENCE_DURATION,
            unit: SECONDS,
            series: BTreeMap::from([(series.clone(), Point::Histogram(histogram.clone()))]),
        };
        let point = |metrics: Vec<Metric>| match metrics[0].series.get(&series) {
            Some(Point::Histogram(histogram)) => histogram.clone(),
            other => panic!("a histogram: {other:?}"),
        };
        assert_eq!(point(starts.take(&[histogram(&more)], time(400))), more);
        let fell = point(starts.take(&[histogram(&fewer)], time(460)));
        assert_eq!((fell.count, fell.sum), (0, 0.0));
        let after = point(starts.take(&[histogram(&again)], time(520)));
        assert_eq!((after.count, after.sum), (1, 4.0));
        assert_eq!(after.buckets.iter().sum::<u64>(), 1);
        assert_eq!((after.min, after.max), (None, None));
    }
}
