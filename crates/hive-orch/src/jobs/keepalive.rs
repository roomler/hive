//! Keep-alive by arithmetic (`docs/concepts/cache.md`): a request that keeps a cache warm costs one
//! cheap read of the context, and a session that resumes on a cold cache costs one expensive write
//! of it. A cache is kept warm only where the saving that is expected exceeds what keeping it costs.
//!
//! The likelihood that the session is used before its cache goes cold is a fixed rule until a later
//! block learns it: a session with an open needs-you item will be used, and any other will not, so
//! only a session that waits on the person is kept warm. Since such a session may wait for hours,
//! the requests that keep one item warm never cost more together than the cold start they save:
//! the next one is made only while the sum of the requests so far and the next one stays below
//! the cost of a cold start less the read that the resume pays anyway.

use hive_core::cost::Money;

/// Whether one more request to keep a cache warm is worth it.
///
/// `made` is the count of such requests made already for the same open item; `read` is the price of
/// one read of the context from the cache, which each request and the warm resume pay; `cold` is
/// the price of the resume on a cold cache (`CacheState::cold_start` of the projection of the
/// cost). A session without an open needs-you item is never kept warm.
pub fn worth_another(waits_on_the_person: bool, made: u32, read: Money, cold: Money) -> bool {
    if !waits_on_the_person {
        return false;
    }
    let (read, cold) = (u128::from(u64::from(read)), u128::from(u64::from(cold)));
    let Some(saved) = cold.checked_sub(read) else {
        return false;
    };
    (u128::from(made) + 1) * read < saved
}
