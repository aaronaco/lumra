//! Names that the add-on and the program that installs it share. Neither needs all of them.
#![allow(dead_code)]
use windows::core::GUID;

pub const CLSID: GUID = GUID::from_u128(0x5b0e6c52_7c1d_4f0a_9a53_1f6f0f6f7a11);
/// Windows' own provider for the PIN.
pub const PIN: GUID = GUID::from_u128(0xd6886603_9d2f_4eb2_b667_1971041fa96b);
pub const FONT: &str = "Inter.ttf";
pub const LOG: &str = "log.txt";
/// "password" or "pin". Nothing: the add-on does nothing. "crash", "crash late", "freeze" and "own key" are for the tests.
pub const MODE: &str = "mode.txt";
/// Windows starts a crashed sign-in screen again, with us in it, so a mistake of ours could lock somebody out. Each start
/// is counted here until our page has lived for two seconds, and each PIN or password until Windows has answered. After
/// two that did not get that far, we stay away.
pub const STARTS: &str = "tries.txt";
pub const SENDS: &str = "sends.txt";
/// Our page came while nobody was signed in, and in which sign-in session. It goes when somebody gets in, or goes on with
/// Windows' own screen. If it is still there after a restart, somebody was stuck: then that whole start is for Windows.
pub const ALONE: &str = "alone.txt";
/// How the last one who was signed in writes the time. Windows cannot tell that before somebody signs in.
pub const CLOCK: &str = "clock.txt";
pub const ENOUGH: u32 = 2;
