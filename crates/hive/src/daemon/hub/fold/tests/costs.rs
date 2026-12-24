//! The rows of the page of the costs, read once before its call takes the hub (`Hub::costs_apart`).

use hive_api::contract::cost::{CostAmounts, CostLine};
use hive_core::id::{AgentId, RANDOM_BYTES};
use uuid::Uuid;

use super::*;

/// The rows of a store, which note each read of them.
struct Noting {
    rows: Box<dyn FoldedRead + Send + Sync>,
    reads: Arc<Mutex<Vec<String>>>,
}

impl Noting {
    fn read(&self, what: String) -> &dyn FoldedRead {
        self.reads.lock().expect("the reads").push(what);
        self.rows.as_ref()
    }
}

impl FoldedRead for Noting {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        let what = format!("{family} of {mark:?}, {order:?} after {after:?}, {narrow:?}, {limit}");
        (self.read(what)).page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        (self.read(format!("{family} {key}"))).row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.read(format!("{key:?}")).found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.read(format!("the group of {run}")).group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.read(format!("the group of {run}"))
            .group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.read("the groups".to_owned()).folded()
    }

    fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
        self.read("the keys".to_owned()).keys(each)
    }
}

/// A folded group with 500 lines of cost on each of `days` days from `first` on.
fn lines_of(first: Timestamp, days: i64, mark: Mark) -> Folded {
    let run = RunId::new(first, [1; RANDOM_BYTES]);
    let session = SessionId::new(first, [2; RANDOM_BYTES]);
    let rows = (0..days * 500)
        .map(|n| {
            let last_at = after(first, n / 500 * DAY_MS + n % 500);
            let line = CostLine {
                project: ProjectId::new(first, [3; RANDOM_BYTES]),
                run,
                agent: AgentId::new(first, [4; RANDOM_BYTES]),
                session,
                tier: None,
                role: None,
                account: None,
                node: NodeId::new(first, [5; RANDOM_BYTES]),
                harness: "claude-code".parse().expect("a harness"),
                model: None,
                day: (last_at.to_string()[..10].parse()).expect("a day"),
                last_at,
                amounts: CostAmounts::default(),
            };
            let place = Place {
                at: Some(last_at),
                id: Uuid::from_u128(u128::try_from(n).expect("a number") + 1),
            };
            Row {
                run: Some(run),
                session: Some(session),
                data: Some(serde_json::to_string(&line).expect("a line")),
                ..Row::new(COSTS, format!("{session} {n}"), place)
            }
        })
        .collect();
    Folded {
        group: Group::of(run),
        mark,
        at: Position::new(StoreId::from_uuid(Uuid::from_u128(7)), NonZeroU64::MIN, 0),
        rows,
    }
}

/// Before the call of a page of the costs the daemon reads the very pages of rows that the call
/// reads, whatever days it names, and none where the query is refused.
#[test]
fn the_rows_read_before_the_page_of_the_costs_are_those_that_its_call_reads() {
    let first: Timestamp = "2030-01-01T00:00:00.000Z".parse().expect("a time");
    let mut bench = Bench::new("fold-costs", after(first, 20 * DAY_MS));
    let noting = |bench: &Bench| {
        let reads = Arc::<Mutex<Vec<String>>>::default();
        let rows = Noting {
            rows: bench.store_reader(),
            reads: Arc::clone(&reads),
        };
        let taken = move || core::mem::take(&mut *reads.lock().expect("the reads"));
        (rows, taken)
    };
    let (by_the_call, called) = noting(&bench);
    let (before, read) = noting(&bench);
    let mut hub = bench.hub_reading(Box::new(by_the_call));
    hub.read_rows_apart_on(Arc::new(before));
    let mark = hub.fold.as_ref().expect("the hub folds").mark;
    let Writes::Own(store) = &mut hub.writes else {
        panic!("the hub writes its store");
    };
    rows_of(store)
        .fold(&[lines_of(first, 10, mark)])
        .expect("the store takes the rows");
    let costs = hub.costs_apart().expect("the hub reads the costs apart");
    let _ = called();
    // Ten days of 500 lines, a thousand to a page, and two days on either side of those asked for.
    for (query, status, pages) in [
        ("", 200, 6),
        ("by=model,day", 200, 6),
        ("from=2030-01-07", 200, 4),
        ("to=2030-01-02", 200, 3),
        ("from=2030-01-05&to=2030-01-05", 200, 3),
        ("from=2030-01-20", 200, 1),
        ("from=yesterday", 400, 0),
        ("days=2030-01-05", 400, 0),
    ] {
        costs.read(query);
        let read = read();
        let target = format!("/v1/cost?{query}");
        let (gave, _) = asked(&mut hub, "GET", &target, &[], b"");
        assert_eq!(gave, status, "{target}");
        assert_eq!(read, called(), "{target}: the reads before the call");
        assert_eq!(read.len(), pages, "{target}: {read:#?}");
    }
}
