# Changelog

## [0.4.0](https://github.com/pixelactstudio/pocketop/compare/v0.3.0...v0.4.0) (2027-01-01)


### Features

* CPU and memory of containers, and batteries, on Windows and macOS ([#139](https://github.com/pixelactstudio/pocketop/issues/139)) ([1594982](https://github.com/pixelactstudio/pocketop/commit/15949827b389ac80e08ca26d65125079dc1dafc6))
* crashes, busy disks, SATA health, clock speed and priorities on Windows ([#136](https://github.com/pixelactstudio/pocketop/issues/136)) ([048086f](https://github.com/pixelactstudio/pocketop/commit/048086f625c62af63902b5f5c30f23bca1ba0659))
* **mobile:** graphs for fans, and names that say what a sensor is ([#130](https://github.com/pixelactstudio/pocketop/issues/130)) ([61c34ef](https://github.com/pixelactstudio/pocketop/commit/61c34ef9a664b00f70160548265e5587a25202bf))
* **mobile:** look for updates at each start, and show in the button how far they are ([#141](https://github.com/pixelactstudio/pocketop/issues/141)) ([8097cdf](https://github.com/pixelactstudio/pocketop/commit/8097cdf54b3ef56294a56da436246fd6cca6d79d))
* **mobile:** say once that Tailscale is off, and open it ([#142](https://github.com/pixelactstudio/pocketop/issues/142)) ([8097cdf](https://github.com/pixelactstudio/pocketop/commit/8097cdf54b3ef56294a56da436246fd6cca6d79d))
* network use per process, crashes and logs on macOS ([#138](https://github.com/pixelactstudio/pocketop/issues/138)) ([dc185f7](https://github.com/pixelactstudio/pocketop/commit/dc185f7f6ab896eee999cc9ee5d9348c27022c9e))
* read fans, processor power and more sensors from LibreHardwareMonitor on Windows ([#135](https://github.com/pixelactstudio/pocketop/issues/135)) ([98d39a6](https://github.com/pixelactstudio/pocketop/commit/98d39a6e596b0636199a5491797d1d74a06f1068))
* services, open ports and connections on macOS ([#137](https://github.com/pixelactstudio/pocketop/issues/137)) ([9bac797](https://github.com/pixelactstudio/pocketop/commit/9bac797dddde6a80d380b67e16c98b17c810cacb))
* show temperatures on Windows ([#131](https://github.com/pixelactstudio/pocketop/issues/131)) ([90db960](https://github.com/pixelactstudio/pocketop/commit/90db9606f1ca4a925a259ef0e3400654d54e94bb))


### Fixes

* send crash reports only for crashes of Pocketop itself ([#143](https://github.com/pixelactstudio/pocketop/issues/143)) ([ef19772](https://github.com/pixelactstudio/pocketop/commit/ef197727da7c8551cc744ffda328257640861014))
* **web:** add a sitemap and what else search engines look for ([#128](https://github.com/pixelactstudio/pocketop/issues/128)) ([43d2f76](https://github.com/pixelactstudio/pocketop/commit/43d2f7686953ca12ad942a0d55be3d0bbcb10a29))

## [0.3.0](https://github.com/pixelactstudio/pocketop/compare/v0.2.0...v0.3.0) (2026-12-31)


### Features

* **agent:** offer to install the helper when a device gets a right that needs it ([#122](https://github.com/pixelactstudio/pocketop/issues/122)) ([59f47c7](https://github.com/pixelactstudio/pocketop/commit/59f47c79d5e43871c45d9692765e95088740d82c))
* ask a few questions on the first start, and record containers by default ([#108](https://github.com/pixelactstudio/pocketop/issues/108)) ([114e3b3](https://github.com/pixelactstudio/pocketop/commit/114e3b367c7ad3cadd7c01df01366de29ae56c16))
* **client:** what the page and the app share for adding and sharing machines ([#118](https://github.com/pixelactstudio/pocketop/issues/118)) ([a8b0c27](https://github.com/pixelactstudio/pocketop/commit/a8b0c27f956d9a0ad91ac9d6d40820fcf8c73639))
* **history:** keep what paired devices did, and choose how many processes are listed by name ([#111](https://github.com/pixelactstudio/pocketop/issues/111)) ([ac33ced](https://github.com/pixelactstudio/pocketop/commit/ac33ced0fd200a71b24130093417f7b10947a9d6))
* **install:** name who may use the agent with --owner ([#112](https://github.com/pixelactstudio/pocketop/issues/112)) ([55ddff7](https://github.com/pixelactstudio/pocketop/commit/55ddff730eeae6acc13490b0de2e754f19090e52))
* list the requests in pocketop api --help, with a text for AI agents ([#100](https://github.com/pixelactstudio/pocketop/issues/100)) ([9a4483b](https://github.com/pixelactstudio/pocketop/commit/9a4483b07f9ab02c2432d7a3a404f0328c80f0c9))
* **mobile:** add several machines with one code, share them, and remove devices ([#120](https://github.com/pixelactstudio/pocketop/issues/120)) ([0f25add](https://github.com/pixelactstudio/pocketop/commit/0f25add8ae4f034a03ee88ea4cab63f2891ee5cf))
* **mobile:** drag machines into your own order ([#94](https://github.com/pixelactstudio/pocketop/issues/94)) ([76efdca](https://github.com/pixelactstudio/pocketop/commit/76efdcae2c2b53a8c3c3d9b2342c2ea164e95a75))
* **mobile:** pin a graphics card to the overview, and a page for each network interface ([#102](https://github.com/pixelactstudio/pocketop/issues/102)) ([9cd8b47](https://github.com/pixelactstudio/pocketop/commit/9cd8b473631d382105f8daa3adf24abaf6f6697c))
* **mobile:** show how an update goes, and what is new with moving pictures ([#103](https://github.com/pixelactstudio/pocketop/issues/103)) ([f4eb8bf](https://github.com/pixelactstudio/pocketop/commit/f4eb8bf9c21e86c214f27519721e325df222d4db))
* **mobile:** show temperatures and the health of drives beside the graphs ([#125](https://github.com/pixelactstudio/pocketop/issues/125)) ([f5dc10b](https://github.com/pixelactstudio/pocketop/commit/f5dc10b4d9158b69ad5e95eda3af3d66afffab7d))
* **mobile:** two pages on foldable phones and tablets ([#107](https://github.com/pixelactstudio/pocketop/issues/107)) ([41cfa8f](https://github.com/pixelactstudio/pocketop/commit/41cfa8fc2cf53e4ba0070ed97a8f42e0fa909903))
* open Pocketop with the short command pkt ([#88](https://github.com/pixelactstudio/pocketop/issues/88)) ([b01d609](https://github.com/pixelactstudio/pocketop/commit/b01d6096d5c6ac1da32d9b228c11cb5fdab6dd72))
* pair and manage devices with questions in the terminal ([#86](https://github.com/pixelactstudio/pocketop/issues/86)) ([7f920b5](https://github.com/pixelactstudio/pocketop/commit/7f920b51039efd5cd48e5e68350bb6d1c786880e))
* record when and why programs crash or run out of memory ([#97](https://github.com/pixelactstudio/pocketop/issues/97)) ([7bc2033](https://github.com/pixelactstudio/pocketop/commit/7bc2033fc7620d6ddd8d33567aa75cbd44e874a0))
* **remote:** let other devices in from a paired one, and pair over several networks at once ([#114](https://github.com/pixelactstudio/pocketop/issues/114)) ([aac908f](https://github.com/pixelactstudio/pocketop/commit/aac908fb952d0bf38e8da8399f1f81e140f2d89e))
* **remote:** let the devices of your own Tailscale account in without pairing ([#115](https://github.com/pixelactstudio/pocketop/issues/115)) ([f5aa2bf](https://github.com/pixelactstudio/pocketop/commit/f5aa2bff24d6687554e3d6c85f0b7c6ed0c847f0))
* say what happened around a moment in the past with why --at ([#101](https://github.com/pixelactstudio/pocketop/issues/101)) ([d5bf88b](https://github.com/pixelactstudio/pocketop/commit/d5bf88bac51af2fd6e7ee7d27657a83abf5a6fee))
* say when the machine restarted, and whether it shut down cleanly ([#98](https://github.com/pixelactstudio/pocketop/issues/98)) ([4f9e234](https://github.com/pixelactstudio/pocketop/commit/4f9e234596c6e51e6fb3c0ebd0bcc3ed6e8aa1a5))
* set the ports and the sign-in time of pocketop web in the config file ([#109](https://github.com/pixelactstudio/pocketop/issues/109)) ([ad62709](https://github.com/pixelactstudio/pocketop/commit/ad627091bbd996d93d685f5cfb4d279337de558a))
* show how much of its original capacity a battery still holds ([#105](https://github.com/pixelactstudio/pocketop/issues/105)) ([15828bd](https://github.com/pixelactstudio/pocketop/commit/15828bdeaa6b032a3d0f83192bc373249adf1110))
* show your machines in the browser with pocketop web ([#91](https://github.com/pixelactstudio/pocketop/issues/91)) ([8335e44](https://github.com/pixelactstudio/pocketop/commit/8335e440047afc8fd764b6a66f61983cf228a11b))
* tell when a disk is failing, and how worn an SSD is ([#106](https://github.com/pixelactstudio/pocketop/issues/106)) ([59f0eaa](https://github.com/pixelactstudio/pocketop/commit/59f0eaafc4daa7f70dd3480a4345f9dd048a6193))
* **tui:** make the built-in interface simpler to read, with calm lists and a full page for each process ([#95](https://github.com/pixelactstudio/pocketop/issues/95)) ([ccae009](https://github.com/pixelactstudio/pocketop/commit/ccae009b70788267bec7203706a5f587b870e2d3))
* **web:** add machines without pairing each, and show them on another device ([#119](https://github.com/pixelactstudio/pocketop/issues/119)) ([d71f330](https://github.com/pixelactstudio/pocketop/commit/d71f330f8c2772a8b8a6088e628d9ff4257cf480))
* **web:** bring the nightly page to life and update the measured numbers ([#90](https://github.com/pixelactstudio/pocketop/issues/90)) ([b21e356](https://github.com/pixelactstudio/pocketop/commit/b21e3567792bc0c8fa24a0ca4304d8bb9060bdcf))
* **web:** show temperatures beside the numbers and put what does nothing in one line ([0a2f78c](https://github.com/pixelactstudio/pocketop/commit/0a2f78cb2e995e978af2a05a9b158889ad09c543))
* **web:** show temperatures beside the numbers, and idle programs in one line ([#126](https://github.com/pixelactstudio/pocketop/issues/126)) ([0a2f78c](https://github.com/pixelactstudio/pocketop/commit/0a2f78cb2e995e978af2a05a9b158889ad09c543))
* **web:** the server of the page finds and adds machines of Tailscale ([#116](https://github.com/pixelactstudio/pocketop/issues/116)) ([0bc08b6](https://github.com/pixelactstudio/pocketop/commit/0bc08b6d303c58d1b1bb98b680279b0a225935d2))
* **web:** the server of the page reaches machines over SSH ([#117](https://github.com/pixelactstudio/pocketop/issues/117)) ([0b017d9](https://github.com/pixelactstudio/pocketop/commit/0b017d98cd0f50df202f7f94b499d296f8d6fc13))


### Fixes

* ask about usage data once, and open faces from an administrator terminal on Windows ([#92](https://github.com/pixelactstudio/pocketop/issues/92)) ([08450f2](https://github.com/pixelactstudio/pocketop/commit/08450f26c09b5fac3e7b06d5e256e81fa7f3c960))
* **mobile:** ask about usage data only once ([#93](https://github.com/pixelactstudio/pocketop/issues/93)) ([5e56c4e](https://github.com/pixelactstudio/pocketop/commit/5e56c4ee7be1d9b2b5b4f0070305228afe2f784d))
* show crash reports in the logs, and stop alerts about crash handlers ([#99](https://github.com/pixelactstudio/pocketop/issues/99)) ([82cbc63](https://github.com/pixelactstudio/pocketop/commit/82cbc63a7d162fade9e38ecb6ae275be4e72f634))
* show in pocketop api --help how to ask for logs and history ([#104](https://github.com/pixelactstudio/pocketop/issues/104)) ([5fbc702](https://github.com/pixelactstudio/pocketop/commit/5fbc70215a5a7e6c9c87c72927a813dc4465bbf1))
* **web:** list a machine once, however it was added ([#121](https://github.com/pixelactstudio/pocketop/issues/121)) ([9c0895b](https://github.com/pixelactstudio/pocketop/commit/9c0895b76efe584fbb15101a4e7882cd5db103e4))

## [0.2.0](https://github.com/pixelactstudio/pocketop/compare/v0.1.0...v0.2.0) (2026-12-28)


### Features

* add ten ready-made faces ([9152953](https://github.com/pixelactstudio/pocketop/commit/91529532eb51d56c52f81775ddde20d6d63032eb))
* **agent:** tell over the API what is out of the ordinary, with a `why` request ([#74](https://github.com/pixelactstudio/pocketop/issues/74)) ([b5bb70a](https://github.com/pixelactstudio/pocketop/commit/b5bb70a785ef3555cfd2766ee7dff3ec655f76b0))
* build a nightly for each push to main and update nightly installs from it ([#64](https://github.com/pixelactstudio/pocketop/issues/64)) ([7d81c76](https://github.com/pixelactstudio/pocketop/commit/7d81c76cafe0ef23165df75b7ed0c88b3bd58bef))
* check for a new version of the Android app and install it ([e48c902](https://github.com/pixelactstudio/pocketop/commit/e48c902e15e195a1d10040e8aaa51a9ef67ac209))
* **cli:** say what is out of the ordinary with `pocketop why` ([#70](https://github.com/pixelactstudio/pocketop/issues/70)) ([030654a](https://github.com/pixelactstudio/pocketop/commit/030654a87ecfcd07526819131de018b0c249d30f))
* get, choose and remove faces with one command each ([#25](https://github.com/pixelactstudio/pocketop/issues/25)) ([ff2743b](https://github.com/pixelactstudio/pocketop/commit/ff2743bbbcc7694590876f7ee9beedb50ccc1b23))
* improve the Android app after the first test on a phone ([#18](https://github.com/pixelactstudio/pocketop/issues/18)) ([9423f05](https://github.com/pixelactstudio/pocketop/commit/9423f0571746f418a59f1fb76e7b6938581af3ae))
* let any program take the place of the terminal interface ([#12](https://github.com/pixelactstudio/pocketop/issues/12)) ([792cc79](https://github.com/pixelactstudio/pocketop/commit/792cc79b5d58ace619a3b25d81b00b48edc79abd))
* look for new versions, and update with one command ([#30](https://github.com/pixelactstudio/pocketop/issues/30)) ([bf34484](https://github.com/pixelactstudio/pocketop/commit/bf3448463a2adb5e24900fbbbdcfcf3a3a572f82))
* **mobile:** check for a new version of the Android app and install it ([#43](https://github.com/pixelactstudio/pocketop/issues/43)) ([e48c902](https://github.com/pixelactstudio/pocketop/commit/e48c902e15e195a1d10040e8aaa51a9ef67ac209))
* **mobile:** help with a machine that is offline, alerts about one thing, and a graph that you can hold ([#79](https://github.com/pixelactstudio/pocketop/issues/79)) ([46bcf17](https://github.com/pixelactstudio/pocketop/commit/46bcf1745874fb501410fbc91886c73ae023f6a8))
* **mobile:** places that no menu lists, and answers to a long pull, 100 days and a year ([#82](https://github.com/pixelactstudio/pocketop/issues/82)) ([345dcbe](https://github.com/pixelactstudio/pocketop/commit/345dcbee7284a2cc19326372b03f4080ddced602))
* **mobile:** say alerts in short words, group repeats and list ports by program ([#78](https://github.com/pixelactstudio/pocketop/issues/78)) ([13a5afb](https://github.com/pixelactstudio/pocketop/commit/13a5afb793891cbb76c0ef5e821291294120ad1a))
* **mobile:** send usage data and crash reports, with switches for the phone and its machines ([#35](https://github.com/pixelactstudio/pocketop/issues/35)) ([bd53ceb](https://github.com/pixelactstudio/pocketop/commit/bd53ceb1e03811875fac0ed59205899f4e328e3c))
* **mobile:** show memory cache, disk busy and inodes, clock speed and addresses ([#73](https://github.com/pixelactstudio/pocketop/issues/73)) ([803565a](https://github.com/pixelactstudio/pocketop/commit/803565af87ff699e641f6974caeb6ce46f9997ab))
* **mobile:** show more about a machine, and what is out of the ordinary on it ([#77](https://github.com/pixelactstudio/pocketop/issues/77)) ([4d96eae](https://github.com/pixelactstudio/pocketop/commit/4d96eae05269aa690310ccb66bee92701c9f7dad))
* rebuild the Android app, with background reading, notifications and widgets ([#16](https://github.com/pixelactstudio/pocketop/issues/16)) ([8eb774d](https://github.com/pixelactstudio/pocketop/commit/8eb774d7e31f4ed61bac88c39dcbe7ed12271601))
* redesign the website and add the Android download ([#10](https://github.com/pixelactstudio/pocketop/issues/10)) ([a60dce2](https://github.com/pixelactstudio/pocketop/commit/a60dce2bbe4ed9818ec8be670110ed3bd99cd518))
* send usage data and crash reports, and make them easy to turn off ([#31](https://github.com/pixelactstudio/pocketop/issues/31)) ([fb1018b](https://github.com/pixelactstudio/pocketop/commit/fb1018bdf896cb015a29123cc698bab6a29dc5f9))
* show the ready-made faces on the website ([6a249c5](https://github.com/pixelactstudio/pocketop/commit/6a249c5ba16ff8f29836b346542943a4a0e117d6))
* show what other monitors show, and let the terminal pause and send signals ([#33](https://github.com/pixelactstudio/pocketop/issues/33)) ([233665a](https://github.com/pixelactstudio/pocketop/commit/233665ac48445366633a6e40a02afdbeb4305ab8))
* **tui:** change the priority of a process ([#72](https://github.com/pixelactstudio/pocketop/issues/72)) ([6d507cf](https://github.com/pixelactstudio/pocketop/commit/6d507cf986244b6cce44d5058ea98a5bdff316b0))
* **tui:** filter with "or" and "not" ([#71](https://github.com/pixelactstudio/pocketop/issues/71)) ([5b6a8b0](https://github.com/pixelactstudio/pocketop/commit/5b6a8b05595f68cf6a7360956e35c5b8d28f8736))
* **web:** add a privacy page, and take usage data only after a question or a notice ([#34](https://github.com/pixelactstudio/pocketop/issues/34)) ([5da8ebd](https://github.com/pixelactstudio/pocketop/commit/5da8ebd4f24a9f2c83a1ab3c8b39bfb413ca7b34))
* **web:** compare Pocketop with other monitors on the home page ([#84](https://github.com/pixelactstudio/pocketop/issues/84)) ([595a196](https://github.com/pixelactstudio/pocketop/commit/595a1962ef431f7c5e8dedae8e31c9c83a7d7a77))
* **web:** show how to install, update and remove it with each package manager ([#37](https://github.com/pixelactstudio/pocketop/issues/37)) ([ab3efa6](https://github.com/pixelactstudio/pocketop/commit/ab3efa637a655c95dad3206d561cb837ddb160a2))
* **web:** show one face at a time, with room around it ([#32](https://github.com/pixelactstudio/pocketop/issues/32)) ([e5e6745](https://github.com/pixelactstudio/pocketop/commit/e5e674579fcd53b1135c60782cd02351e9b3a523))
* **web:** show where the network use went in one bar, and answer it in the title ([#46](https://github.com/pixelactstudio/pocketop/issues/46)) ([d14838e](https://github.com/pixelactstudio/pocketop/commit/d14838e8cda210969a539b0f6cd73c9c6db6412b))
* write a file for bug reports with pocketop report ([#26](https://github.com/pixelactstudio/pocketop/issues/26)) ([941567e](https://github.com/pixelactstudio/pocketop/commit/941567e06cc7709f63a5806a00d2cda04f938b8f))


### Fixes

* **agent:** correct charts of the past, and several numbers on Windows ([#39](https://github.com/pixelactstudio/pocketop/issues/39)) ([d1c4d66](https://github.com/pixelactstudio/pocketop/commit/d1c4d66e5a271fcab7b1419de95a2d41acfdad02))
* **agent:** keep recording when a driver hangs, and correct several readings on Linux ([#29](https://github.com/pixelactstudio/pocketop/issues/29)) ([f2be945](https://github.com/pixelactstudio/pocketop/commit/f2be9453a24ce0dbd1e25878ae06c9a413f51646))
* **agent:** keep the averages when many processes come and go at the size limit ([#51](https://github.com/pixelactstudio/pocketop/issues/51)) ([7fccda8](https://github.com/pixelactstudio/pocketop/commit/7fccda82ff631282bed6b7d30d9474c518d393ae))
* **agent:** record a change of usage data only when something changes ([#47](https://github.com/pixelactstudio/pocketop/issues/47)) ([17555c7](https://github.com/pixelactstudio/pocketop/commit/17555c76ee52fee2a4b953f834f25dbf28ab3d78))
* **agent:** show sizes from 1 GB on in GB ([#81](https://github.com/pixelactstudio/pocketop/issues/81)) ([b2321a3](https://github.com/pixelactstudio/pocketop/commit/b2321a372e9c3c040372012bd5447bd372b72ca2))
* **agent:** trust no settings of the user in an administrator's terminal on Windows ([#48](https://github.com/pixelactstudio/pocketop/issues/48)) ([128dcff](https://github.com/pixelactstudio/pocketop/commit/128dcff65b215ec91b1994e3ce15beb3e165a5d0))
* **mobile:** retry by hand, steady live graphs, one scroll and a pulsing live mark ([#75](https://github.com/pixelactstudio/pocketop/issues/75)) ([41b5f33](https://github.com/pixelactstudio/pocketop/commit/41b5f3308cb034d0464aa8c2869dcb281bf40e7b))
* **mobile:** show the random number that is really used ([#45](https://github.com/pixelactstudio/pocketop/issues/45)) ([e214b41](https://github.com/pixelactstudio/pocketop/commit/e214b4147cc0cd97ce4824d19ac9d078fe29b87a))
* **web:** keep the analytics of Cloudflare out of the pages ([#42](https://github.com/pixelactstudio/pocketop/issues/42)) ([227c326](https://github.com/pixelactstudio/pocketop/commit/227c3266a46e69a40e885e08dcf6edef70e0b592))
* **web:** state idle numbers that hold on a real desktop ([#59](https://github.com/pixelactstudio/pocketop/issues/59)) ([f8b34c7](https://github.com/pixelactstudio/pocketop/commit/f8b34c7f3f053a58ae265d6a5f5468f4b690b6f4))


### Performance

* **agent:** ask systemd only for what changed, and without `systemctl` ([#76](https://github.com/pixelactstudio/pocketop/issues/76)) ([3c7fa9e](https://github.com/pixelactstudio/pocketop/commit/3c7fa9ef04e927e43cbdd70f9df3f155215e0ff4))
* **agent:** copy the names and commands of processes no more ([#68](https://github.com/pixelactstudio/pocketop/issues/68)) ([5718e1f](https://github.com/pixelactstudio/pocketop/commit/5718e1ff19bbef9954929e55746813ce83200b3e))
* **agent:** keep files open and ask the kernel in one go ([#61](https://github.com/pixelactstudio/pocketop/issues/61)) ([f5eacae](https://github.com/pixelactstudio/pocketop/commit/f5eacae652ef43ad7bdffa33fd3494dfe2828205))
* **agent:** read all processes from the kernel in one go ([#62](https://github.com/pixelactstudio/pocketop/issues/62)) ([ab3f773](https://github.com/pixelactstudio/pocketop/commit/ab3f77345fdeb150a25b544274d49aedee0f065f))
* **agent:** use a quarter less CPU in the background ([#65](https://github.com/pixelactstudio/pocketop/issues/65)) ([700ea8e](https://github.com/pixelactstudio/pocketop/commit/700ea8eb762511c6b7d577a418c49f94ef13c398))
* **agent:** use less CPU for the list of services ([#56](https://github.com/pixelactstudio/pocketop/issues/56)) ([36b0cb8](https://github.com/pixelactstudio/pocketop/commit/36b0cb8913db73974ea0a60368d9478ce4a57379))
* **tui:** use half the memory ([#66](https://github.com/pixelactstudio/pocketop/issues/66)) ([6020cc3](https://github.com/pixelactstudio/pocketop/commit/6020cc3c4a8f480e9d3a64da537df6137edc311e))

## 0.1.0 (2026-12-24)

The first release of Pocketop, a system monitor for Linux and Windows, written in Rust.

### What it does

* **Interface in the terminal:** processor, memory, disks, network, GPU, temperatures, battery, processes, services, containers, open ports and logs
* **Agent:** a small background service that records what the machine does, so you can look back at a moment and see what was running
* **Alerts:** rules for common problems are there from the start, with messages through ntfy, Gotify, Telegram, Discord, Slack, mail or a webhook
* **Private:** no accounts and no cloud. Nothing is sent anywhere unless you set it up

### Install

```sh
# Linux and macOS
curl -fsSL https://pocketop.damnlabs.com/install.sh | sh
```

```powershell
# Windows, in PowerShell as administrator
irm https://pocketop.damnlabs.com/install.ps1 | iex
```

Packages for Debian, Ubuntu, Fedora and openSUSE are on the [download page](https://pocketop.damnlabs.com/download), and everything else is in the [docs](https://pocketop.damnlabs.com/docs).

### Good to know

* This is early software. Settings and commands can still change before 1.0
* macOS gets best-effort support: it has no services, open ports, battery or network use per process
* The Windows program is not signed yet, so Windows warns about it
* The Android app is in this release as `pocketop-android.apk`
