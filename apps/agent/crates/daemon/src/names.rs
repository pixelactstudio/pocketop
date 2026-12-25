//! Names of addresses, from the resolver of the machine. It is only asked about addresses that a
//! client got from here. Otherwise a device could look through the private network of the machine.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pocketop_core::protocol::HostName;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout_at};

use crate::outside::aside;

const MOST_AT_ONCE: usize = 50;
const PATIENCE: Duration = Duration::from_secs(2);
/// A resolver that does not answer holds on to a thread for longer than anybody waits.
const LOOKUPS: usize = 32;
/// Of these, for one device with all its connections. The others still get names then.
const LOOKUPS_EACH: usize = 8;
/// Addresses to remember. One answer about usage has up to 1000.
const MOST_KNOWN: usize = 4_000;
/// How long a name counts, and also that there is none.
const LASTS: Duration = Duration::from_secs(600);

type Lookup = fn(IpAddr) -> Option<String>;

pub struct Names {
    places: Arc<Semaphore>,
    known: Arc<Mutex<Known>>,
    /// For all programs on this machine together.
    pub local: Arc<Semaphore>,
}

#[derive(Default)]
struct Known {
    entries: HashMap<IpAddr, Entry>,
    /// Counts what was given out.
    last: u64,
}

struct Entry {
    /// The number when a client got it the last time.
    given: u64,
    answer: Option<(Instant, Option<String>)>,
}

enum Found {
    /// No client has it from here.
    Strange,
    Open,
    Answer(Option<String>),
}

impl Known {
    fn give(&mut self, address: IpAddr) {
        self.last += 1;
        let given = self.last;
        let entry = self.entries.entry(address.to_canonical());
        let new = Entry {
            given,
            answer: None,
        };
        entry.or_insert(new).given = given;
        if self.entries.len() > MOST_KNOWN {
            let mut numbers: Vec<_> = self.entries.values().map(|entry| entry.given).collect();
            let (_, middle, _) = numbers.select_nth_unstable(MOST_KNOWN / 2);
            let middle = *middle;
            self.entries.retain(|_, entry| entry.given >= middle);
        }
    }

    fn find(&self, address: IpAddr, now: Instant) -> Found {
        match self.entries.get(&address) {
            None => Found::Strange,
            Some(entry) => match &entry.answer {
                Some((at, name)) if now - *at < LASTS => Found::Answer(name.clone()),
                _ => Found::Open,
            },
        }
    }
}

impl Default for Names {
    fn default() -> Self {
        Self {
            places: Arc::new(Semaphore::new(LOOKUPS)),
            known: Arc::default(),
            local: Self::turns(),
        }
    }
}

impl Names {
    pub fn turns() -> Arc<Semaphore> {
        Arc::new(Semaphore::new(LOOKUPS_EACH))
    }

    #[cfg(test)]
    pub fn knows(&self, address: IpAddr) -> bool {
        !matches!(self.find(address, Instant::now()), Found::Strange)
    }

    /// Remembers what a client is about to get.
    pub fn give(&self, addresses: impl Iterator<Item = IpAddr>) {
        let mut known = self.known.lock().unwrap();
        addresses.for_each(|address| known.give(address));
    }

    /// In the order of `addresses`. What is no address, is not from here or is not known in time
    /// has no name.
    pub async fn look_up(
        &self,
        addresses: Vec<String>,
        turns: &Arc<Semaphore>,
        name_of: Lookup,
    ) -> Result<Vec<HostName>, String> {
        if addresses.len() > MOST_AT_ONCE {
            return Err(format!("At most {MOST_AT_ONCE} addresses at once"));
        }
        let deadline = Instant::now() + PATIENCE;
        let mut lookups = JoinSet::new();
        let mut names = Vec::with_capacity(addresses.len());
        for (index, text) in addresses.into_iter().enumerate() {
            let address = text.parse().map(|address: IpAddr| address.to_canonical());
            let name = match address {
                Ok(address) => match self.find(address, Instant::now()) {
                    Found::Strange => None,
                    Found::Answer(name) => name,
                    Found::Open => {
                        let name = self.ask(address, turns.clone(), name_of);
                        lookups.spawn(async move { (index, name.await) });
                        None
                    }
                },
                Err(_) => None,
            };
            names.push(HostName {
                address: text,
                name,
            });
        }
        while let Ok(Some(found)) = timeout_at(deadline, lookups.join_next()).await {
            if let Ok((index, name)) = found {
                names[index].name = name;
            }
        }
        Ok(names)
    }

    fn find(&self, address: IpAddr, now: Instant) -> Found {
        self.known.lock().unwrap().find(address, now)
    }

    /// The answer is kept, also when it comes after the client has left.
    fn ask(
        &self,
        address: IpAddr,
        turns: Arc<Semaphore>,
        name_of: Lookup,
    ) -> impl Future<Output = Option<String>> + use<> {
        let (places, known) = (self.places.clone(), self.known.clone());
        async move {
            let held = (turns.acquire_owned().await, places.acquire_owned().await);
            // The same question may have been in front of this one.
            if let Found::Answer(name) = known.lock().unwrap().find(address, Instant::now()) {
                return name;
            }
            let name = aside("names", move |_| {
                let _held = held;
                let name = name_of(address);
                if let Some(entry) = known.lock().unwrap().entries.get_mut(&address) {
                    entry.answer = Some((Instant::now(), name.clone()));
                }
                name
            });
            name.await.ok().flatten()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slow_for_v6(address: IpAddr) -> Option<String> {
        if address.is_ipv6() {
            std::thread::sleep(Duration::from_secs(4));
        }
        Some(format!("host-{address}"))
    }

    fn list(count: u32, v6: bool) -> Vec<String> {
        let address = |host| match v6 {
            true => format!("fd00::{host}"),
            false => format!("10.0.0.{host}"),
        };
        (1..=count).map(address).collect()
    }

    fn give(names: &Names, addresses: &[String]) {
        names.give(addresses.iter().map(|address| address.parse().unwrap()));
    }

    fn found(names: Result<Vec<HostName>, String>) -> usize {
        let names = names.unwrap().into_iter();
        names.filter(|name| name.name.is_some()).count()
    }

    #[tokio::test]
    async fn slow_ones_hold_up_no_other_device() {
        let names = Names::default();
        let (slow, quick) = (list(50, true), list(50, false));
        give(&names, &slow);
        give(&names, &quick);
        let (first, second) = (Names::turns(), Names::turns());
        let start = Instant::now();
        assert_eq!(found(names.look_up(slow, &first, slow_for_v6).await), 0);
        assert!(start.elapsed() < Duration::from_secs(4));
        // The lookups of the first one still run.
        assert_eq!(first.available_permits(), 0);
        let all = names.look_up(quick.clone(), &second, slow_for_v6).await;
        let given: Vec<_> = all.iter().flatten().map(|name| &name.address).collect();
        assert_eq!(given, quick.iter().collect::<Vec<_>>());
        assert_eq!(found(all), 50);
        // Their answers come too late for that client, but the next one gets them.
        while first.available_permits() < LOOKUPS_EACH {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let never = |_| panic!("it is known");
        let some = list(8, true);
        assert_eq!(found(names.look_up(some, &second, never).await), 8);
    }

    #[tokio::test]
    async fn only_what_was_given_out_has_a_name() {
        let names = Names::default();
        let turns = Names::turns();
        let wrong = ["other", "10.0.0.1; reboot", "", "10.0.0.0/8", "10.0.0.7"];
        let mut addresses: Vec<String> = wrong.map(Into::into).into();
        addresses.push("10.0.0.1".into());
        addresses.push("::ffff:10.0.0.2".into());
        give(&names, &list(2, false));
        let all = names.look_up(addresses.clone(), &turns, slow_for_v6).await;
        let all = all.unwrap();
        let given: Vec<_> = all.iter().map(|name| name.address.clone()).collect();
        assert_eq!(given, addresses);
        let names_only: Vec<_> = all.iter().map(|name| name.name.as_deref()).collect();
        assert_eq!(names_only[..5], [None; 5]);
        assert_eq!(
            names_only[5..],
            [Some("host-10.0.0.1"), Some("host-10.0.0.2")]
        );
        let many = vec!["10.0.0.1".to_owned(); 51];
        assert!(names.look_up(many, &turns, slow_for_v6).await.is_err());
    }

    #[tokio::test]
    async fn answers_are_kept_for_a_while_and_so_is_none() {
        let names = Names::default();
        let turns = Names::turns();
        give(&names, &list(1, false));
        let address: IpAddr = "10.0.0.1".parse().unwrap();
        names.ask(address, turns.clone(), |_| None).await;
        let again = |lookup: Lookup| names.look_up(list(1, false), &turns, lookup);
        assert_eq!(found(again(|_| panic!("it is known")).await), 0);
        let later = names.find(address, Instant::now() + LASTS);
        assert!(matches!(later, Found::Open));
    }

    #[test]
    fn remembers_only_the_newest() {
        let names = Names::default();
        let address = |number: u32| IpAddr::from(number.to_be_bytes());
        names.give((0..50_000).map(address));
        let count = names.known.lock().unwrap().entries.len();
        assert!((MOST_KNOWN / 2..=MOST_KNOWN).contains(&count));
        let find = |number| names.find(address(number), Instant::now());
        assert!(matches!(find(49_999), Found::Open));
        assert!(matches!(find(1), Found::Strange));
    }
}
