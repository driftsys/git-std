# Changelog

## [0.13.0] (2026-12-25)

### Changed Behaviour

A bump now stops with an error in more cases. The most important ones are:

- the tag of the new version exists already; `--release-as` with `--no-tag` or
  `--no-commit` still continues ([#745])
- an existing changelog that the bump updates cannot be read ([#739])
- a version file cannot be written ([#719], [#733])
- with `--push`: the remote has a release tag on another object ([#721]), does
  not support atomic pushes ([#716]), or `push.recurseSubmodules` is `only`
  ([#749])
- with `--stable`: no branch is checked out ([#749]), or the configuration
  cannot be read ([#739]) or is not valid TOML ([#742])
- the trailing pattern of a required lifecycle hook command matches no file
  ([#689])
- in a monorepo: a required lifecycle hook fails ([#692]), a package fails
  ([#714]), or a package with `scheme = "patch"` has a breaking change and
  `--force` is not given ([#726])
- in a monorepo, with these options: `--prerelease`, `--first-release`,
  `--first-major-release`, `--release-as` with an exact version, or
  `--release-as` with a level but without `--package` ([#708])

A bump can also give another result:

- except with calver, a release tag outside the history of the branch counts
  only if its version is not higher than the version in the version files
  ([#745])
- except with calver, the first release starts from the version in the version
  files ([#738])
- a `VERSION` file next to a manifest is updated too ([#743])
- in a monorepo, `--push` pushes the release ([#709]), and a package with
  `scheme = "patch"` gets only patch versions ([#726])

### Bug Fixes

- **standard-changelog:** keep new releases above old ones in unusual files
  ([#757]) ([ba38197])
- **release:** skip crates that are already published ([#755]) ([1c5dd8f])
- **git-std:** suggest an atomic push and refuse a push of only submodules
  ([#749]) ([4c920d9]), closes [#735], [#736]
- **git-std:** keep one Unreleased section and find the root in hooks ([#747])
  ([3b7930f]), closes [#603], refs [#701], closes [#725], [#701]
- **release:** install on macOS without a token, and close gaps in tests and
  checks ([#746]) ([44d7365]), closes [#497], [#551], [#579], [#582], [#627],
  [#675], [#496], [#750]
- **git-std:** start a bump from the latest release of the branch ([#745])
  ([5eb17ef]), closes [#737]
- **git-std:** accept a workspace that lists its root as a member ([#744])
  ([6894f80]), closes [#730]
- **git-std:** update a VERSION file next to a manifest ([#743]) ([2f245e4]),
  closes [#731]
- **git-std:** set the patch scheme of a stable branch for the whole project
  ([#742]) ([0949395]), closes [#727]
- **git-std:** keep a changelog that cannot be read ([#739]) ([9235178]), closes
  [#724]
- **git-std:** start the first release from the version in the files ([#738])
  ([321f6fd]), closes [#718]
- **git-std:** write the version in [tool.poetry] without poetry ([#733])
  ([308f16a]), closes [#715]
- **git-std:** keep the version of a package in a custom Cargo manifest ([#734])
  ([49414eb]), closes [#706]
- **git-std:** refuse to push a release tag that the remote has already ([#721])
  ([36a486f]), closes [#717]
- **git-std:** update path dependencies between Cargo crates in a bump ([#732])
  ([0561437]), closes [#697]
- **git-std:** tag monorepo releases with shared versions ([#729]) ([29803a2]),
  closes [#712]
- **git-std:** apply scheme = "patch" to packages in monorepo mode ([#726])
  ([900fee5]), closes [#707]
- **git-std:** use the changelog settings of a package in git std changelog
  ([#722]) ([fe85204]), closes [#705]
- **git-std:** stop a bump when a version file cannot be written ([#719])
  ([ee10899]), closes [#713]
- **git-std:** push a release with git std bump --push atomically ([#716])
  ([6c5a2b5]), closes [#710]
- **git-std:** report failures of a monorepo bump as in a single-package bump
  ([#714]) ([72a5a62]), closes [#696]
- **git-std:** push a monorepo release with --push ([#709]) ([4b86ce6])
- **git-std:** accept the tags of a monorepo bump in git std tag ([#711])
  ([dfda6e7])
- **git-std:** refuse bump options that monorepo mode ignored ([#708])
  ([7a0fb11])
- **standard-changelog:** list the changelog sections in the configured order
  ([#703]) ([36ac600])
- **git-std:** release matching lock files in a monorepo bump ([#702])
  ([674cbdd])
- **git-std:** read the configuration from the root of the work tree ([#700])
  ([eaa7388]), closes [#691]
- **git-std:** run the bump lifecycle hooks in monorepo mode ([#692])
  ([7174e3e]), closes [#686]
- **git-std:** keep package versions when a monorepo bump writes the root
  ([#698]) ([728bb17])
- **git-std:** run bump hook commands with their trailing pattern ([#689])
  ([3e58b1b]), closes [#687]
- **git-std:** state in the hook texts that $@ has no staged deletions ([#682])
  ([16e2f4e]), closes [#574], refs [#574], [#574]
- **git-std:** correct the default mode of hook commands in the help ([#684])
  ([f43245b])
- **git-std:** pass staged names that are not UTF-8 to hook commands unchanged
  ([#680]) ([d84591b]), closes [#677]
- **git-std:** report a submodule pointer that a hook command stages ([#679])
  ([e38e7cc]), closes [#678]
- **git-std:** report files a hook command stages and name the recovery steps
  ([#676]) ([1bdad59]), closes [#635]

[0.13.0]: https://github.com/driftsys/git-std/compare/v0.12.2...v0.13.0
[ba38197]: https://github.com/driftsys/git-std/commit/ba38197
[#757]: https://github.com/driftsys/git-std/issues/757
[1c5dd8f]: https://github.com/driftsys/git-std/commit/1c5dd8f
[#755]: https://github.com/driftsys/git-std/issues/755
[4c920d9]: https://github.com/driftsys/git-std/commit/4c920d9
[#749]: https://github.com/driftsys/git-std/issues/749
[#735]: https://github.com/driftsys/git-std/issues/735
[#736]: https://github.com/driftsys/git-std/issues/736
[3b7930f]: https://github.com/driftsys/git-std/commit/3b7930f
[#747]: https://github.com/driftsys/git-std/issues/747
[#603]: https://github.com/driftsys/git-std/issues/603
[#701]: https://github.com/driftsys/git-std/issues/701
[#725]: https://github.com/driftsys/git-std/issues/725
[44d7365]: https://github.com/driftsys/git-std/commit/44d7365
[#746]: https://github.com/driftsys/git-std/issues/746
[#497]: https://github.com/driftsys/git-std/issues/497
[#551]: https://github.com/driftsys/git-std/issues/551
[#579]: https://github.com/driftsys/git-std/issues/579
[#582]: https://github.com/driftsys/git-std/issues/582
[#627]: https://github.com/driftsys/git-std/issues/627
[#675]: https://github.com/driftsys/git-std/issues/675
[#496]: https://github.com/driftsys/git-std/issues/496
[#750]: https://github.com/driftsys/git-std/issues/750
[5eb17ef]: https://github.com/driftsys/git-std/commit/5eb17ef
[#745]: https://github.com/driftsys/git-std/issues/745
[#737]: https://github.com/driftsys/git-std/issues/737
[6894f80]: https://github.com/driftsys/git-std/commit/6894f80
[#744]: https://github.com/driftsys/git-std/issues/744
[#730]: https://github.com/driftsys/git-std/issues/730
[2f245e4]: https://github.com/driftsys/git-std/commit/2f245e4
[#743]: https://github.com/driftsys/git-std/issues/743
[#731]: https://github.com/driftsys/git-std/issues/731
[0949395]: https://github.com/driftsys/git-std/commit/0949395
[#742]: https://github.com/driftsys/git-std/issues/742
[#727]: https://github.com/driftsys/git-std/issues/727
[9235178]: https://github.com/driftsys/git-std/commit/9235178
[#739]: https://github.com/driftsys/git-std/issues/739
[#724]: https://github.com/driftsys/git-std/issues/724
[321f6fd]: https://github.com/driftsys/git-std/commit/321f6fd
[#738]: https://github.com/driftsys/git-std/issues/738
[#718]: https://github.com/driftsys/git-std/issues/718
[308f16a]: https://github.com/driftsys/git-std/commit/308f16a
[#733]: https://github.com/driftsys/git-std/issues/733
[#715]: https://github.com/driftsys/git-std/issues/715
[49414eb]: https://github.com/driftsys/git-std/commit/49414eb
[#734]: https://github.com/driftsys/git-std/issues/734
[#706]: https://github.com/driftsys/git-std/issues/706
[36a486f]: https://github.com/driftsys/git-std/commit/36a486f
[#721]: https://github.com/driftsys/git-std/issues/721
[#717]: https://github.com/driftsys/git-std/issues/717
[0561437]: https://github.com/driftsys/git-std/commit/0561437
[#732]: https://github.com/driftsys/git-std/issues/732
[#697]: https://github.com/driftsys/git-std/issues/697
[29803a2]: https://github.com/driftsys/git-std/commit/29803a2
[#729]: https://github.com/driftsys/git-std/issues/729
[#712]: https://github.com/driftsys/git-std/issues/712
[900fee5]: https://github.com/driftsys/git-std/commit/900fee5
[#726]: https://github.com/driftsys/git-std/issues/726
[#707]: https://github.com/driftsys/git-std/issues/707
[fe85204]: https://github.com/driftsys/git-std/commit/fe85204
[#722]: https://github.com/driftsys/git-std/issues/722
[#705]: https://github.com/driftsys/git-std/issues/705
[ee10899]: https://github.com/driftsys/git-std/commit/ee10899
[#719]: https://github.com/driftsys/git-std/issues/719
[#713]: https://github.com/driftsys/git-std/issues/713
[6c5a2b5]: https://github.com/driftsys/git-std/commit/6c5a2b5
[#716]: https://github.com/driftsys/git-std/issues/716
[#710]: https://github.com/driftsys/git-std/issues/710
[72a5a62]: https://github.com/driftsys/git-std/commit/72a5a62
[#714]: https://github.com/driftsys/git-std/issues/714
[#696]: https://github.com/driftsys/git-std/issues/696
[4b86ce6]: https://github.com/driftsys/git-std/commit/4b86ce6
[#709]: https://github.com/driftsys/git-std/issues/709
[dfda6e7]: https://github.com/driftsys/git-std/commit/dfda6e7
[#711]: https://github.com/driftsys/git-std/issues/711
[7a0fb11]: https://github.com/driftsys/git-std/commit/7a0fb11
[#708]: https://github.com/driftsys/git-std/issues/708
[36ac600]: https://github.com/driftsys/git-std/commit/36ac600
[#703]: https://github.com/driftsys/git-std/issues/703
[674cbdd]: https://github.com/driftsys/git-std/commit/674cbdd
[#702]: https://github.com/driftsys/git-std/issues/702
[eaa7388]: https://github.com/driftsys/git-std/commit/eaa7388
[#700]: https://github.com/driftsys/git-std/issues/700
[#691]: https://github.com/driftsys/git-std/issues/691
[7174e3e]: https://github.com/driftsys/git-std/commit/7174e3e
[#692]: https://github.com/driftsys/git-std/issues/692
[#686]: https://github.com/driftsys/git-std/issues/686
[728bb17]: https://github.com/driftsys/git-std/commit/728bb17
[#698]: https://github.com/driftsys/git-std/issues/698
[3e58b1b]: https://github.com/driftsys/git-std/commit/3e58b1b
[#689]: https://github.com/driftsys/git-std/issues/689
[#687]: https://github.com/driftsys/git-std/issues/687
[16e2f4e]: https://github.com/driftsys/git-std/commit/16e2f4e
[#682]: https://github.com/driftsys/git-std/issues/682
[#574]: https://github.com/driftsys/git-std/issues/574
[f43245b]: https://github.com/driftsys/git-std/commit/f43245b
[#684]: https://github.com/driftsys/git-std/issues/684
[d84591b]: https://github.com/driftsys/git-std/commit/d84591b
[#680]: https://github.com/driftsys/git-std/issues/680
[#677]: https://github.com/driftsys/git-std/issues/677
[e38e7cc]: https://github.com/driftsys/git-std/commit/e38e7cc
[#679]: https://github.com/driftsys/git-std/issues/679
[#678]: https://github.com/driftsys/git-std/issues/678
[1bdad59]: https://github.com/driftsys/git-std/commit/1bdad59
[#676]: https://github.com/driftsys/git-std/issues/676
[#635]: https://github.com/driftsys/git-std/issues/635

## [0.12.2] (2026-12-09)

### Refactoring

- **git-std:** split commit module below the file size limit ([#626])
  ([702233d]), closes [#621]

### Bug Fixes

- **git-std:** handle a staged deletion whose file differs only in case ([#656])
  ([6b8a012]), closes [#640]
- **git-std:** make the directory case hint work from a subdirectory ([#657])
  ([ecc9823]), closes [#652]
- **git-std:** pass long path lists on stdin and narrow the first-commit warning
  ([#653]) ([2ccbaa3]), closes [#641]
- **git-std:** keep a staged link when its unstaged edit changes its type
  ([#649]) ([1db066b]), closes [#646]
- **git-std:** lint against the remote main in just verify ([#648]) ([485724c])
- **git-std:** keep staged type changes through the fix-mode stash ([#644])
  ([c6b901a]), closes [#633]
- **git-std:** handle staged deletions, first commits and subdirectory runs in
  fix mode ([#636]) ([af78f67]), closes [#632], [#634], [#638]
- **git-std:** back up files a hook changes outside the staged set ([#631])
  ([e05d6ad]), closes [#624]
- **git-std:** resolve changelog edge cases for tag prefixes, ranges and custom
  types ([#628]) ([ef49fde]), closes [#623]
- **git-std:** keep unstaged edits out of the commit in fix-mode hooks ([#625])
  ([236f592]), closes [#607]
- **git-std:** write a changelog section for every released version ([#622])
  ([05cdc6f]), fixes [#618]
- **git-std:** read staged paths without quoting in the pre-commit stash dance
  ([#614]) ([b7d1c78]), closes [#606], refs [#606]
- **git-std:** stop the pre-commit stash dance early on a directory case
  mismatch ([#613]) ([982e547]), closes [#609]
- **git-std:** keep case-only renames through the pre-commit stash dance
  ([#605]) ([cd08674]), closes [#604], refs [#604], [#604], [#604]
- **release:** bind verification to the requested tag ([#602]) ([98a8ba4])
- **git-std:** preserve merge state during fix hooks ([#600]) ([3a6db3f]),
  closes [#591]

### Features

- **git-std:** add --allow-empty to git std commit ([#619]) ([2c0b033]), closes
  [#617]

### Documentation

- **git-std:** name the case-swapping rename in restore_target_names ([#655])
  ([b4e7d33]), closes [#650]
- **git-std:** expect a short commit body in std-commit ([#643]) ([44a5a1b])

[0.12.2]: https://github.com/driftsys/git-std/compare/v0.12.1...v0.12.2
[702233d]: https://github.com/driftsys/git-std/commit/702233d
[#626]: https://github.com/driftsys/git-std/issues/626
[#621]: https://github.com/driftsys/git-std/issues/621
[6b8a012]: https://github.com/driftsys/git-std/commit/6b8a012
[#656]: https://github.com/driftsys/git-std/issues/656
[#640]: https://github.com/driftsys/git-std/issues/640
[ecc9823]: https://github.com/driftsys/git-std/commit/ecc9823
[#657]: https://github.com/driftsys/git-std/issues/657
[#652]: https://github.com/driftsys/git-std/issues/652
[2ccbaa3]: https://github.com/driftsys/git-std/commit/2ccbaa3
[#653]: https://github.com/driftsys/git-std/issues/653
[#641]: https://github.com/driftsys/git-std/issues/641
[1db066b]: https://github.com/driftsys/git-std/commit/1db066b
[#649]: https://github.com/driftsys/git-std/issues/649
[#646]: https://github.com/driftsys/git-std/issues/646
[485724c]: https://github.com/driftsys/git-std/commit/485724c
[#648]: https://github.com/driftsys/git-std/issues/648
[c6b901a]: https://github.com/driftsys/git-std/commit/c6b901a
[#644]: https://github.com/driftsys/git-std/issues/644
[#633]: https://github.com/driftsys/git-std/issues/633
[af78f67]: https://github.com/driftsys/git-std/commit/af78f67
[#636]: https://github.com/driftsys/git-std/issues/636
[#632]: https://github.com/driftsys/git-std/issues/632
[#634]: https://github.com/driftsys/git-std/issues/634
[#638]: https://github.com/driftsys/git-std/issues/638
[e05d6ad]: https://github.com/driftsys/git-std/commit/e05d6ad
[#631]: https://github.com/driftsys/git-std/issues/631
[#624]: https://github.com/driftsys/git-std/issues/624
[ef49fde]: https://github.com/driftsys/git-std/commit/ef49fde
[#628]: https://github.com/driftsys/git-std/issues/628
[#623]: https://github.com/driftsys/git-std/issues/623
[236f592]: https://github.com/driftsys/git-std/commit/236f592
[#625]: https://github.com/driftsys/git-std/issues/625
[#607]: https://github.com/driftsys/git-std/issues/607
[05cdc6f]: https://github.com/driftsys/git-std/commit/05cdc6f
[#622]: https://github.com/driftsys/git-std/issues/622
[#618]: https://github.com/driftsys/git-std/issues/618
[b7d1c78]: https://github.com/driftsys/git-std/commit/b7d1c78
[#614]: https://github.com/driftsys/git-std/issues/614
[#606]: https://github.com/driftsys/git-std/issues/606
[982e547]: https://github.com/driftsys/git-std/commit/982e547
[#613]: https://github.com/driftsys/git-std/issues/613
[#609]: https://github.com/driftsys/git-std/issues/609
[cd08674]: https://github.com/driftsys/git-std/commit/cd08674
[#605]: https://github.com/driftsys/git-std/issues/605
[#604]: https://github.com/driftsys/git-std/issues/604
[98a8ba4]: https://github.com/driftsys/git-std/commit/98a8ba4
[#602]: https://github.com/driftsys/git-std/issues/602
[3a6db3f]: https://github.com/driftsys/git-std/commit/3a6db3f
[#600]: https://github.com/driftsys/git-std/issues/600
[#591]: https://github.com/driftsys/git-std/issues/591
[2c0b033]: https://github.com/driftsys/git-std/commit/2c0b033
[#619]: https://github.com/driftsys/git-std/issues/619
[#617]: https://github.com/driftsys/git-std/issues/617
[b4e7d33]: https://github.com/driftsys/git-std/commit/b4e7d33
[#655]: https://github.com/driftsys/git-std/issues/655
[#650]: https://github.com/driftsys/git-std/issues/650
[44a5a1b]: https://github.com/driftsys/git-std/commit/44a5a1b
[#643]: https://github.com/driftsys/git-std/issues/643

## [0.12.1] (2026-11-15)

### Bug Fixes

- **release:** collect man pages from Cargo build metadata ([#598]) ([f477c99]),
  closes [#597]

[0.12.1]: https://github.com/driftsys/git-std/compare/v0.12.0...v0.12.1
[f477c99]: https://github.com/driftsys/git-std/commit/f477c99
[#598]: https://github.com/driftsys/git-std/issues/598
[#597]: https://github.com/driftsys/git-std/issues/597

## [0.12.0] (2026-11-15)

### Features

- **release:** support agent-managed release workflows ([#593]) ([fa34e9a]),
  closes [#592], refs [#592], [#592]

### Bug Fixes

- **release:** validate independent unpublished Cargo members against their own
  versions when tagging workspace releases ([#595]).

- **standard-changelog:** bound references and deduplicate breaking notes
  ([bfc7a0e]), closes [#587]
- **git-std:** include hook-staged release outputs ([198518a]), closes [#583]

### BREAKING CHANGES

- Mutating bumps reject staged, unstaged and nonignored untracked changes before running hooks. Dirty dry-run remains available.

[0.12.0]: https://github.com/driftsys/git-std/compare/v0.11.19...v0.12.0
[fa34e9a]: https://github.com/driftsys/git-std/commit/fa34e9a
[#593]: https://github.com/driftsys/git-std/issues/593
[#595]: https://github.com/driftsys/git-std/issues/595
[#592]: https://github.com/driftsys/git-std/issues/592
[bfc7a0e]: https://github.com/driftsys/git-std/commit/bfc7a0e
[#587]: https://github.com/driftsys/git-std/issues/587
[198518a]: https://github.com/driftsys/git-std/commit/198518a
[#583]: https://github.com/driftsys/git-std/issues/583

## [0.11.19] (2026-09-23)

### Bug Fixes

- **release:** restore verification gate ([#580]) ([#581]) ([42415ec])
- **git-std:** forward Git arguments to hook commands ([#573]) ([6eb5179])
- **release:** handle dependabot install smoke checks ([#570]) ([1a28552])

### Features

- **git-std:** add managed Git LFS setup ([#572]) ([9f623b6]), closes [#572]

[0.11.19]: https://github.com/driftsys/git-std/compare/v0.11.18...v0.11.19
[42415ec]: https://github.com/driftsys/git-std/commit/42415ec
[#580]: https://github.com/driftsys/git-std/issues/580
[#581]: https://github.com/driftsys/git-std/issues/581
[6eb5179]: https://github.com/driftsys/git-std/commit/6eb5179
[#573]: https://github.com/driftsys/git-std/issues/573
[1a28552]: https://github.com/driftsys/git-std/commit/1a28552
[#570]: https://github.com/driftsys/git-std/issues/570
[9f623b6]: https://github.com/driftsys/git-std/commit/9f623b6
[#572]: https://github.com/driftsys/git-std/issues/572

## [0.11.17] (2026-09-14)

### Bug Fixes

- **git-std:** skip checks for deletion-only pushes ([#567]) ([1e9ec47]), closes
  [#539]

[0.11.17]: https://github.com/driftsys/git-std/compare/v0.11.16...v0.11.17
[1e9ec47]: https://github.com/driftsys/git-std/commit/1e9ec47
[#567]: https://github.com/driftsys/git-std/issues/567
[#539]: https://github.com/driftsys/git-std/issues/539

## [0.11.16] (2026-09-13)

### Features

- **git-std:** add Folio CLI contracts and release integrity ([#557])
  ([bc8bbd8])

[0.11.16]: https://github.com/driftsys/git-std/compare/v0.11.15...v0.11.16
[bc8bbd8]: https://github.com/driftsys/git-std/commit/bc8bbd8
[#557]: https://github.com/driftsys/git-std/issues/557

## [0.11.15] (2026-09-05)

### Bug Fixes

- **git-std:** treat an empty lint range as a no-op ([5d62e44]), closes [#545]

[0.11.15]: https://github.com/driftsys/git-std/compare/v0.11.14...v0.11.15
[5d62e44]: https://github.com/driftsys/git-std/commit/5d62e44
[#545]: https://github.com/driftsys/git-std/issues/545

## [0.11.14] (2026-07-26)

### Documentation

- **git-std:** explain git std init in onboarding docs ([#537]) ([74dfee4]),
  closes [#536]

[0.11.14]: https://github.com/driftsys/git-std/compare/v0.11.13...v0.11.14
[74dfee4]: https://github.com/driftsys/git-std/commit/74dfee4
[#537]: https://github.com/driftsys/git-std/issues/537
[#536]: https://github.com/driftsys/git-std/issues/536

## [0.11.13] (2026-07-24)

### Bug Fixes

- **git-std:** make restage_deletions survive file-to-directory transitions
  ([#535]) ([5c78799]), closes [#533]
- **git-std:** preserve hash in footer issue references ([#531]) ([a49a30d]),
  closes [#526]
- **git-std:** keep hook stash after a failed apply ([#530]) ([0cd6f54]), closes
  [#527]
- **git-std:** fail init before mutating state when no TTY ([d9c38ee]), closes
  [#504]
- **git-std:** isolate pre-commit stash from the shared worktree stack
  ([a6f8a7b]), closes [#511]
- **git-std:** replace convco with git std lint for commit validation ([#514])
  ([ee8a846])

### Documentation

- **git-std:** replace npx skills with upskill and fix its SSOT layout ([#532])
  ([ee38701]), closes [#498]
- **git-std:** clarify bump rules and --release-as escape hatch ([#520])
  ([81d56e6]), refs [#518]
- **git-std:** add glob version_files recipe ([#516]) ([4d39039])
- **git-std:** hide internal SPEC from published book ([35af532])

### Features

- **git-std:** add root/cross-cutting meta-scope for commit scope discovery
  ([#529]) ([ecd1d82]), closes [#524]
- **git-std:** gate the first 0.x to 1.0 major version promotion ([#523])
  ([ef0a513]), refs [#505]
- **git-std:** surface unmatched scopes in context and commit prompt ([#522])
  ([7cc93e4]), refs [#521]
- **git-std:** support glob patterns in version_files paths ([#515]) ([6674a48])

[0.11.13]: https://github.com/driftsys/git-std/compare/v0.11.12...v0.11.13
[5c78799]: https://github.com/driftsys/git-std/commit/5c78799
[#535]: https://github.com/driftsys/git-std/issues/535
[#533]: https://github.com/driftsys/git-std/issues/533
[a49a30d]: https://github.com/driftsys/git-std/commit/a49a30d
[#531]: https://github.com/driftsys/git-std/issues/531
[#526]: https://github.com/driftsys/git-std/issues/526
[0cd6f54]: https://github.com/driftsys/git-std/commit/0cd6f54
[#530]: https://github.com/driftsys/git-std/issues/530
[#527]: https://github.com/driftsys/git-std/issues/527
[d9c38ee]: https://github.com/driftsys/git-std/commit/d9c38ee
[#504]: https://github.com/driftsys/git-std/issues/504
[a6f8a7b]: https://github.com/driftsys/git-std/commit/a6f8a7b
[#511]: https://github.com/driftsys/git-std/issues/511
[ee8a846]: https://github.com/driftsys/git-std/commit/ee8a846
[#514]: https://github.com/driftsys/git-std/issues/514
[ee38701]: https://github.com/driftsys/git-std/commit/ee38701
[#532]: https://github.com/driftsys/git-std/issues/532
[#498]: https://github.com/driftsys/git-std/issues/498
[81d56e6]: https://github.com/driftsys/git-std/commit/81d56e6
[#520]: https://github.com/driftsys/git-std/issues/520
[#518]: https://github.com/driftsys/git-std/issues/518
[4d39039]: https://github.com/driftsys/git-std/commit/4d39039
[#516]: https://github.com/driftsys/git-std/issues/516
[35af532]: https://github.com/driftsys/git-std/commit/35af532
[ecd1d82]: https://github.com/driftsys/git-std/commit/ecd1d82
[#529]: https://github.com/driftsys/git-std/issues/529
[#524]: https://github.com/driftsys/git-std/issues/524
[ef0a513]: https://github.com/driftsys/git-std/commit/ef0a513
[#523]: https://github.com/driftsys/git-std/issues/523
[#505]: https://github.com/driftsys/git-std/issues/505
[7cc93e4]: https://github.com/driftsys/git-std/commit/7cc93e4
[#522]: https://github.com/driftsys/git-std/issues/522
[#521]: https://github.com/driftsys/git-std/issues/521
[6674a48]: https://github.com/driftsys/git-std/commit/6674a48
[#515]: https://github.com/driftsys/git-std/issues/515

## [0.11.12] (2026-05-01)

### Bug Fixes

- **git-std:** install.sh works when piped from curl ([#501]) ([95f900b])

[0.11.12]: https://github.com/driftsys/git-std/compare/v0.11.11...v0.11.12
[95f900b]: https://github.com/driftsys/git-std/commit/95f900b
[#501]: https://github.com/driftsys/git-std/issues/501

## [0.11.11] (2026-05-01)

### Refactoring

- **git-std:** inline run_refresh into run ([a69ea9d])
- **git-std:** remove skill scaffolding from init, restructure skills/ to
  agentskills.io format ([#499]) ([1e8187a])

### Documentation

- **git-std:** fix USAGE.md and CONFIG.md consistency with implementation
  ([#492]) ([6176f91])

[0.11.11]: https://github.com/driftsys/git-std/compare/v0.11.10...v0.11.11
[a69ea9d]: https://github.com/driftsys/git-std/commit/a69ea9d
[1e8187a]: https://github.com/driftsys/git-std/commit/1e8187a
[#499]: https://github.com/driftsys/git-std/issues/499
[6176f91]: https://github.com/driftsys/git-std/commit/6176f91
[#492]: https://github.com/driftsys/git-std/issues/492

## [0.11.10] (2026-04-28)

### Bug Fixes

- **standard-version:** collapse nested if into match guard for clippy 1.95
  ([8ab14b0])

### Refactoring

- **git-std:** extract shared exec_sh primitives from hook runner ([9b3c1a1]),
  closes [#427]
- **git-std:** deduplicate calver date algorithm between version and bump
  ([5070536]), closes [#420]

### Documentation

- **git-std:** add AI agent preferences and use @ include in CLAUDE.md
  ([30e008e])

### Features

- **git-std:** add init --refresh to update skills and merge config ([#483])
  ([1d79314]), closes 472

* feat(git-std): add init --refresh to update skills
  and merge config

--refresh updates skill files from latest templates and
merges missing
config defaults, without touching hooks, bootstrap, or README
markers.
Preserves custom .git-std.toml settings via smart merge., [#471]

- **git-std:** add --update flag for self-updating the binary ([#481])
  ([40bdd5d]), closes [#470]
- **git-std:** smart config merge preserves user customizations during init
  ([#482]) ([46e88c5]), closes [#472]
- **git-std:** complete agent skills scaffolding acceptance criteria
  ([4ad20f4]), closes [#460]

[0.11.10]: https://github.com/driftsys/git-std/compare/v0.11.9...v0.11.10
[8ab14b0]: https://github.com/driftsys/git-std/commit/8ab14b0
[9b3c1a1]: https://github.com/driftsys/git-std/commit/9b3c1a1
[#427]: https://github.com/driftsys/git-std/issues/427
[5070536]: https://github.com/driftsys/git-std/commit/5070536
[#420]: https://github.com/driftsys/git-std/issues/420
[30e008e]: https://github.com/driftsys/git-std/commit/30e008e
[1d79314]: https://github.com/driftsys/git-std/commit/1d79314
[#483]: https://github.com/driftsys/git-std/issues/483
[#471]: https://github.com/driftsys/git-std/issues/471
[40bdd5d]: https://github.com/driftsys/git-std/commit/40bdd5d
[#481]: https://github.com/driftsys/git-std/issues/481
[#470]: https://github.com/driftsys/git-std/issues/470
[46e88c5]: https://github.com/driftsys/git-std/commit/46e88c5
[#482]: https://github.com/driftsys/git-std/issues/482
[#472]: https://github.com/driftsys/git-std/issues/472
[4ad20f4]: https://github.com/driftsys/git-std/commit/4ad20f4
[#460]: https://github.com/driftsys/git-std/issues/460

## [0.11.9] (2026-04-16)

### Features

- **git-std:** suggest commit type in --context based on staged files
  ([a0e8cb0])

### Refactoring

- **git-std:** consolidate skills as SSOT and show update hint on --version
  ([b2996bd])

[0.11.9]: https://github.com/driftsys/git-std/compare/v0.11.8...v0.11.9
[a0e8cb0]: https://github.com/driftsys/git-std/commit/a0e8cb0
[b2996bd]: https://github.com/driftsys/git-std/commit/b2996bd

## [0.11.8] (2026-04-11)

### Features

- **git-std:** allow --force flag to bump without commit-worthy changes
  ([456a416])

[0.11.8]: https://github.com/driftsys/git-std/compare/v0.11.7...v0.11.8
[456a416]: https://github.com/driftsys/git-std/commit/456a416

## [0.11.7] (2026-04-11)

### Documentation

- **git-std:** refactor std-bump skill for better clarity and reactivity
  ([465def3])
- **git-std:** refactor std-commit skill for better clarity and reactivity
  ([d4f6649])

[0.11.7]: https://github.com/driftsys/git-std/compare/v0.11.6...v0.11.7
[465def3]: https://github.com/driftsys/git-std/commit/465def3
[d4f6649]: https://github.com/driftsys/git-std/commit/d4f6649

## [0.11.6] (2026-04-11)

### Features

- **git-std:** add --body flag and commit message guidelines ([a6da27f])

[0.11.6]: https://github.com/driftsys/git-std/compare/v0.11.5...v0.11.6
[a6da27f]: https://github.com/driftsys/git-std/commit/a6da27f

## [0.11.5] (2026-04-08)

### Bug Fixes

- **git-std:** use --completions flag in install snippets and migrate existing
  rc entries ([37bdbf8])

### Refactoring

- **git-std:** split init.rs into bootstrap and scaffold submodules ([35dd404]),
  closes [#418]

[0.11.5]: https://github.com/driftsys/git-std/compare/v0.11.4...v0.11.5
[37bdbf8]: https://github.com/driftsys/git-std/commit/37bdbf8
[35dd404]: https://github.com/driftsys/git-std/commit/35dd404
[#418]: https://github.com/driftsys/git-std/issues/418

## [0.11.4] (2026-04-03)

### Documentation

- migrate schema path, fix docs accuracy ([3692fe9])

### Features

- **git-std:** add std-commit and std-bump agent skills ([486dbdc]), closes
  [#442], [#460], [#461]
- **ecosystem:** wire project manifest ecosystem for bump ([432634b]), closes
  [#430]
- **git-std:** scaffold .git-std.toml on init with taplo schema directive
  ([0740d3a]), closes [#456]
- **git-std:** add missing health hints for [#321] (ACs from [#445]) ([287d745])

### Bug Fixes

- **doctor:** guard unix PermissionsExt behind #[cfg(unix)] ([9690b16])
- **git-std:** improve std-bump branch guard and sync check ([7ba5585]), closes
  [#461]
- **bump:** fix push guard, lifecycle output, JSON field, init templates
  ([75a3b33]), closes 426 — remove (hook-name) suffix from lifecycle hook
  output lines, 423 — guard --push against --no-commit/--no-tag (warn and
  skip), 424 — add pushed_to field to bump --format json output, 443 — git
  std init creates bump lifecycle hook templates
- **doctor:** address [#321] debt ([#339] [#345] [#347]) ([0df261a])

[0.11.4]: https://github.com/driftsys/git-std/compare/v0.11.3...v0.11.4
[3692fe9]: https://github.com/driftsys/git-std/commit/3692fe9
[486dbdc]: https://github.com/driftsys/git-std/commit/486dbdc
[#442]: https://github.com/driftsys/git-std/issues/442
[#460]: https://github.com/driftsys/git-std/issues/460
[#461]: https://github.com/driftsys/git-std/issues/461
[432634b]: https://github.com/driftsys/git-std/commit/432634b
[#430]: https://github.com/driftsys/git-std/issues/430
[0740d3a]: https://github.com/driftsys/git-std/commit/0740d3a
[#456]: https://github.com/driftsys/git-std/issues/456
[287d745]: https://github.com/driftsys/git-std/commit/287d745
[#321]: https://github.com/driftsys/git-std/issues/321
[#445]: https://github.com/driftsys/git-std/issues/445
[9690b16]: https://github.com/driftsys/git-std/commit/9690b16
[7ba5585]: https://github.com/driftsys/git-std/commit/7ba5585
[75a3b33]: https://github.com/driftsys/git-std/commit/75a3b33
[0df261a]: https://github.com/driftsys/git-std/commit/0df261a
[#339]: https://github.com/driftsys/git-std/issues/339
[#345]: https://github.com/driftsys/git-std/issues/345
[#347]: https://github.com/driftsys/git-std/issues/347

## [0.11.3] (2026-04-03)

### Documentation

- **git-std:** improve hook help and add missing hook templates ([6b4c7c6])

### Features

- **git-std:** add --context global flag for agent project awareness
  ([9d0f398]), closes [#440]
- **bump:** require confirmation when bumping on a non-release branch
  ([6835dbf]), fixes 435.
- **doctor:** add hooks health checks and lifecycle hooks ([#445]) ([76858c2])
- **git-std:** fix fish completions and document --push flag ([7f27df8])

### Bug Fixes

- **git-std:** address --context review findings (K0/K1) ([ecdcfa8])
- **ecosystem:** skip Plain fallback when specific ecosystem matched
  ([c7722eb]), fixes 354.
- **doctor:** collapse nested if to satisfy clippy::collapsible_if ([2c84871])

[0.11.3]: https://github.com/driftsys/git-std/compare/v0.11.2...v0.11.3
[6b4c7c6]: https://github.com/driftsys/git-std/commit/6b4c7c6
[9d0f398]: https://github.com/driftsys/git-std/commit/9d0f398
[#440]: https://github.com/driftsys/git-std/issues/440
[6835dbf]: https://github.com/driftsys/git-std/commit/6835dbf
[76858c2]: https://github.com/driftsys/git-std/commit/76858c2
[#445]: https://github.com/driftsys/git-std/issues/445
[7f27df8]: https://github.com/driftsys/git-std/commit/7f27df8
[ecdcfa8]: https://github.com/driftsys/git-std/commit/ecdcfa8
[c7722eb]: https://github.com/driftsys/git-std/commit/c7722eb
[2c84871]: https://github.com/driftsys/git-std/commit/2c84871

## [0.11.2] (2026-04-02)

### Features

- **git-std:** extend --release-as to accept patch/minor/major level names
  ([2b2a860]), closes 437.

### Bug Fixes

- **git-std:** include merged branch commits in walk_commits_for_path
  ([3294f6c])

[0.11.2]: https://github.com/driftsys/git-std/compare/v0.11.1...v0.11.2
[2b2a860]: https://github.com/driftsys/git-std/commit/2b2a860
[3294f6c]: https://github.com/driftsys/git-std/commit/3294f6c

## [0.11.1] (2026-04-01)

### Features

- **cli:** add background update check with version hint ([#383]) ([26015b0])
- **rust:** sync [workspace.dependencies] local path dep versions ([bc12ac9])
- **rust:** remove cargo-edit dependency — native walker is now the only path
  ([94481a0])
- **rust:** native Cargo workspace walker — no cargo-edit required
  ([abed88f]), closes [#431]

### Bug Fixes

- **git-std:** skip publish = false crates in workspace walker ([31b6c54])
- **rust:** warn when [workspace.dependencies] local dep cannot be updated
  ([e222a62])
- **bump:** stage Cargo.lock when version is set via custom [[version_files]]
  ([#429]) ([7813b9d])

[0.11.1]: https://github.com/driftsys/git-std/compare/v0.11.0...v0.11.1
[26015b0]: https://github.com/driftsys/git-std/commit/26015b0
[#383]: https://github.com/driftsys/git-std/issues/383
[bc12ac9]: https://github.com/driftsys/git-std/commit/bc12ac9
[94481a0]: https://github.com/driftsys/git-std/commit/94481a0
[abed88f]: https://github.com/driftsys/git-std/commit/abed88f
[#431]: https://github.com/driftsys/git-std/issues/431
[31b6c54]: https://github.com/driftsys/git-std/commit/31b6c54
[e222a62]: https://github.com/driftsys/git-std/commit/e222a62
[7813b9d]: https://github.com/driftsys/git-std/commit/7813b9d
[#429]: https://github.com/driftsys/git-std/issues/429

## [0.11.0] (2026-04-01)

### Features

- **doctor:** redesign doctor with three-section output, absorb config ([#403])
  ([6fec151])
- **bump:** add --push flag to push commit and tags after release ([#405])
  ([13fb1ed])
- **bump:** add pre-bump, post-version, post-changelog, post-bump lifecycle
  hooks ([#404]) ([9be2497])
- **git-std:** add git std version command ([#402]) ([0c527e0])
- **cli:** add git std init command ([#400]) ([ea6f9a3])
- **cli:** move completions to --completions global flag ([#401]) ([#416])
  ([2919b37])
- **commit:** add --footer and --signoff flags ([#407]) ([#414]) ([9b0ec2e])
- **changelog:** default to stdout and add -w/--write flag ([#411]) ([1c658a2])
- **version:** apply pre-1.0 semver convention for breaking changes ([#413])
  ([cc190f2])
- **cli:** rename check to lint and hooks to hook ([#415]) ([22a88e2])

### Bug Fixes

- **ecosystem:** use ecosystem layer in dry-run path ([#352]) ([#410])
  ([c2c202b])
- **changelog:** split reversed-range warning and add same-commit test ([#391],
  [#392]) ([#409]) ([d900479])

### Refactoring

- split files exceeding size limits ([#212]) ([#412]) ([8f6a960])

[0.11.0]: https://github.com/driftsys/git-std/compare/v0.10.2...v0.11.0
[6fec151]: https://github.com/driftsys/git-std/commit/6fec151
[#403]: https://github.com/driftsys/git-std/issues/403
[13fb1ed]: https://github.com/driftsys/git-std/commit/13fb1ed
[#405]: https://github.com/driftsys/git-std/issues/405
[9be2497]: https://github.com/driftsys/git-std/commit/9be2497
[#404]: https://github.com/driftsys/git-std/issues/404
[0c527e0]: https://github.com/driftsys/git-std/commit/0c527e0
[#402]: https://github.com/driftsys/git-std/issues/402
[ea6f9a3]: https://github.com/driftsys/git-std/commit/ea6f9a3
[#400]: https://github.com/driftsys/git-std/issues/400
[2919b37]: https://github.com/driftsys/git-std/commit/2919b37
[#401]: https://github.com/driftsys/git-std/issues/401
[#416]: https://github.com/driftsys/git-std/issues/416
[9b0ec2e]: https://github.com/driftsys/git-std/commit/9b0ec2e
[#407]: https://github.com/driftsys/git-std/issues/407
[#414]: https://github.com/driftsys/git-std/issues/414
[1c658a2]: https://github.com/driftsys/git-std/commit/1c658a2
[#411]: https://github.com/driftsys/git-std/issues/411
[cc190f2]: https://github.com/driftsys/git-std/commit/cc190f2
[#413]: https://github.com/driftsys/git-std/issues/413
[22a88e2]: https://github.com/driftsys/git-std/commit/22a88e2
[#415]: https://github.com/driftsys/git-std/issues/415
[c2c202b]: https://github.com/driftsys/git-std/commit/c2c202b
[#352]: https://github.com/driftsys/git-std/issues/352
[#410]: https://github.com/driftsys/git-std/issues/410
[d900479]: https://github.com/driftsys/git-std/commit/d900479
[#391]: https://github.com/driftsys/git-std/issues/391
[#392]: https://github.com/driftsys/git-std/issues/392
[#409]: https://github.com/driftsys/git-std/issues/409
[8f6a960]: https://github.com/driftsys/git-std/commit/8f6a960
[#212]: https://github.com/driftsys/git-std/issues/212
[#412]: https://github.com/driftsys/git-std/issues/412

## [0.10.2] (2026-03-31)

### Bug Fixes

- **completions:** add git subcommand wrappers for bash, zsh, and fish
  ([47e8b56])

[0.10.2]: https://github.com/driftsys/git-std/compare/v0.10.1...v0.10.2
[47e8b56]: https://github.com/driftsys/git-std/commit/47e8b56

## [0.10.1] (2026-03-30)

### Bug Fixes

- **ecosystem:** emit warnings for silent error handling ([#353]) ([e9e5d45])

[0.10.1]: https://github.com/driftsys/git-std/compare/v0.10.0...v0.10.1
[e9e5d45]: https://github.com/driftsys/git-std/commit/e9e5d45
[#353]: https://github.com/driftsys/git-std/issues/353

## [0.10.0] (2026-03-30)

### Bug Fixes

- **changelog:** warn when --range arguments are reversed ([69f576e]), fixes
  [#127]
- **hooks:** prevent stash corruption of renames by unstaging first ([b65ff30]),
  fixes [#387]

### Features

- add spinner animation and output capture for hooks run command ([2298e1a])

[0.10.0]: https://github.com/driftsys/git-std/compare/v0.9.0...v0.10.0
[69f576e]: https://github.com/driftsys/git-std/commit/69f576e
[#127]: https://github.com/driftsys/git-std/issues/127
[b65ff30]: https://github.com/driftsys/git-std/commit/b65ff30
[#387]: https://github.com/driftsys/git-std/issues/387
[2298e1a]: https://github.com/driftsys/git-std/commit/2298e1a

## [0.9.0] (2026-03-28)

### Features

- support calver scheme in monorepo mode ([#385]) ([f32d014])
- support calver scheme in monorepo mode ([55832f9]), fixes 377 item 3.
- **cli:** add monorepo CLI polish and changelog command ([#375]) ([eb682aa])
- **cli:** add monorepo CLI polish and changelog command ([d8578d8]), closes
  [#367]
- **bump:** implement per-package apply for monorepo versioning ([#374])
  ([909d3ac])
- **bump:** implement per-package apply for monorepo versioning ([1aaef7b]),
  closes [#366]
- **bump:** add dependency cascade for monorepo versioning ([#373]) ([82b0758])
- **bump:** add dependency cascade for monorepo versioning ([f71b0f8]), closes
  [#365]
- **bump:** add per-package monorepo version plan ([#372]) ([5c783c8])
- add per-package version planning for monorepo bump ([f7d895f]), closes [#364]
- **config:** add workspace auto-discovery ([#371]) ([5a3ca6a])
- **config:** add workspace auto-discovery ([bc11d47]), closes [#362]
- **git:** add path-filtered commit walking ([#370]) ([f76f09e])
- **git:** add path-filtered commit walking ([e50fa10]), closes [#363]
- **config:** add monorepo flag, packages schema, and tag_template ([#369])
  ([85756f2])
- **config:** add monorepo flag, packages schema, and tag_template ([4fb09a1]),
  closes [#361]

### Refactoring

- extract finalize_monorepo_bump into focused helpers ([#382]) ([c7857d9])
- extract finalize_monorepo_bump into focused helpers ([9ac5592]), fixes 377
  items 6 and 7.
- replace unwrap and is_some anti-patterns in monorepo ([#378]) ([3bff7a2])
- replace unwrap and is_some anti-patterns in monorepo ([7be739d]), fixes 377
  items 5 and 6.
- collect tags once in monorepo planning ([#381]) ([38fa62a])
- collect tags once in monorepo planning ([2f480d5]), fixes 377 item 4.
- avoid redundant package discovery in resolved_scopes ([#384]) ([ec68970])
- avoid redundant package discovery in resolved_scopes ([eba1685]), fixes 377
  item 8.
- **doctor:** extract check_line helper, fix hint rendering, deepen tests
  ([#359]) ([f621b1a])

### Documentation

- add monorepo versioning documentation ([#386]) ([d49227d])
- add monorepo versioning documentation ([3e33299])

### Bug Fixes

- use per-package changelog config in monorepo bump ([#380]) ([e941f76])
- use per-package changelog config in monorepo bump ([7b77014]), fixes 377 item
  2.
- use per-package version_files in monorepo bump ([#379]) ([cd64224])
- use per-package version_files in monorepo bump ([82fed7d]), fixes 377 item 1.

[0.9.0]: https://github.com/driftsys/git-std/compare/v0.8.0...v0.9.0
[f32d014]: https://github.com/driftsys/git-std/commit/f32d014
[#385]: https://github.com/driftsys/git-std/issues/385
[55832f9]: https://github.com/driftsys/git-std/commit/55832f9
[eb682aa]: https://github.com/driftsys/git-std/commit/eb682aa
[#375]: https://github.com/driftsys/git-std/issues/375
[d8578d8]: https://github.com/driftsys/git-std/commit/d8578d8
[#367]: https://github.com/driftsys/git-std/issues/367
[909d3ac]: https://github.com/driftsys/git-std/commit/909d3ac
[#374]: https://github.com/driftsys/git-std/issues/374
[1aaef7b]: https://github.com/driftsys/git-std/commit/1aaef7b
[#366]: https://github.com/driftsys/git-std/issues/366
[82b0758]: https://github.com/driftsys/git-std/commit/82b0758
[#373]: https://github.com/driftsys/git-std/issues/373
[f71b0f8]: https://github.com/driftsys/git-std/commit/f71b0f8
[#365]: https://github.com/driftsys/git-std/issues/365
[5c783c8]: https://github.com/driftsys/git-std/commit/5c783c8
[#372]: https://github.com/driftsys/git-std/issues/372
[f7d895f]: https://github.com/driftsys/git-std/commit/f7d895f
[#364]: https://github.com/driftsys/git-std/issues/364
[5a3ca6a]: https://github.com/driftsys/git-std/commit/5a3ca6a
[#371]: https://github.com/driftsys/git-std/issues/371
[bc11d47]: https://github.com/driftsys/git-std/commit/bc11d47
[#362]: https://github.com/driftsys/git-std/issues/362
[f76f09e]: https://github.com/driftsys/git-std/commit/f76f09e
[#370]: https://github.com/driftsys/git-std/issues/370
[e50fa10]: https://github.com/driftsys/git-std/commit/e50fa10
[#363]: https://github.com/driftsys/git-std/issues/363
[85756f2]: https://github.com/driftsys/git-std/commit/85756f2
[#369]: https://github.com/driftsys/git-std/issues/369
[4fb09a1]: https://github.com/driftsys/git-std/commit/4fb09a1
[#361]: https://github.com/driftsys/git-std/issues/361
[c7857d9]: https://github.com/driftsys/git-std/commit/c7857d9
[#382]: https://github.com/driftsys/git-std/issues/382
[9ac5592]: https://github.com/driftsys/git-std/commit/9ac5592
[3bff7a2]: https://github.com/driftsys/git-std/commit/3bff7a2
[#378]: https://github.com/driftsys/git-std/issues/378
[7be739d]: https://github.com/driftsys/git-std/commit/7be739d
[38fa62a]: https://github.com/driftsys/git-std/commit/38fa62a
[#381]: https://github.com/driftsys/git-std/issues/381
[2f480d5]: https://github.com/driftsys/git-std/commit/2f480d5
[ec68970]: https://github.com/driftsys/git-std/commit/ec68970
[#384]: https://github.com/driftsys/git-std/issues/384
[eba1685]: https://github.com/driftsys/git-std/commit/eba1685
[f621b1a]: https://github.com/driftsys/git-std/commit/f621b1a
[#359]: https://github.com/driftsys/git-std/issues/359
[d49227d]: https://github.com/driftsys/git-std/commit/d49227d
[#386]: https://github.com/driftsys/git-std/issues/386
[3e33299]: https://github.com/driftsys/git-std/commit/3e33299
[e941f76]: https://github.com/driftsys/git-std/commit/e941f76
[#380]: https://github.com/driftsys/git-std/issues/380
[7b77014]: https://github.com/driftsys/git-std/commit/7b77014
[cd64224]: https://github.com/driftsys/git-std/commit/cd64224
[#379]: https://github.com/driftsys/git-std/issues/379
[82fed7d]: https://github.com/driftsys/git-std/commit/82fed7d

## [0.8.0] (2026-03-28)

### Features

- **standard-version:** auto-detect project.toml, project.json, project.yaml
  ([841a626])

[0.8.0]: https://github.com/driftsys/git-std/compare/v0.7.0...v0.8.0
[841a626]: https://github.com/driftsys/git-std/commit/841a626

## [0.7.0] (2026-03-28)

### Bug Fixes

- **docs:** add missing revert to default types in schema and CONFIG ([34bd5ab])
- **doctor:** accept absolute path for blame.ignoreRevsFile ([#340]) ([68e7b33])
- **git-std:** address K1 review issues in ecosystem trait ([ee98800])
- **doctor:** fix run_json exit code, lfs filter match, and stale comment
  ([0a939cf])
- **doctor:** fix hooksPath absolute-path comparison and run_json exit code
  ([7877bdf])
- **doctor:** inline dead_code justification and fix run_json exit code
  ([0ba7163])
- **doctor:** use crate::git::workdir import path ([c677616])
- **git-std:** fail fast in hooks install without TTY ([#316]) ([d3f3d2e]),
  closes [#316]
- **git-std:** resolve hooks and bootstrap paths from repo root ([#329])
  ([add2ffe]), closes [#318], [#317]
- **git-std:** write config get JSON null to stdout ([#315]) ([3496a5f]), closes
  [#315]
- **release:** surface crates.io publish failures and improve version check
  ([6b9d2b7])

### Features

- **git-std:** introduce Ecosystem trait for version bump orchestration
  ([526cf92])
- **git-std:** --format json for git std doctor ([e37ccd8])
- **git-std:** config health checks ([2327d66]), closes [#325]
- **doctor:** bootstrap health checks ([3cc9bf0]), closes [#324]
- **git-std:** hooks health checks ([9b8b2cb])
- **doctor:** git std doctor skeleton ([52a5785])
- **git-std:** install man pages and shell completions on install ([63d02f6])
- **release:** add aarch64-linux-musl and Windows release targets ([0fa6925])

[0.7.0]: https://github.com/driftsys/git-std/compare/v0.6.0...v0.7.0
[34bd5ab]: https://github.com/driftsys/git-std/commit/34bd5ab
[68e7b33]: https://github.com/driftsys/git-std/commit/68e7b33
[#340]: https://github.com/driftsys/git-std/issues/340
[ee98800]: https://github.com/driftsys/git-std/commit/ee98800
[0a939cf]: https://github.com/driftsys/git-std/commit/0a939cf
[7877bdf]: https://github.com/driftsys/git-std/commit/7877bdf
[0ba7163]: https://github.com/driftsys/git-std/commit/0ba7163
[c677616]: https://github.com/driftsys/git-std/commit/c677616
[d3f3d2e]: https://github.com/driftsys/git-std/commit/d3f3d2e
[#316]: https://github.com/driftsys/git-std/issues/316
[add2ffe]: https://github.com/driftsys/git-std/commit/add2ffe
[#329]: https://github.com/driftsys/git-std/issues/329
[#318]: https://github.com/driftsys/git-std/issues/318
[#317]: https://github.com/driftsys/git-std/issues/317
[3496a5f]: https://github.com/driftsys/git-std/commit/3496a5f
[#315]: https://github.com/driftsys/git-std/issues/315
[6b9d2b7]: https://github.com/driftsys/git-std/commit/6b9d2b7
[526cf92]: https://github.com/driftsys/git-std/commit/526cf92
[e37ccd8]: https://github.com/driftsys/git-std/commit/e37ccd8
[2327d66]: https://github.com/driftsys/git-std/commit/2327d66
[#325]: https://github.com/driftsys/git-std/issues/325
[3cc9bf0]: https://github.com/driftsys/git-std/commit/3cc9bf0
[#324]: https://github.com/driftsys/git-std/issues/324
[9b8b2cb]: https://github.com/driftsys/git-std/commit/9b8b2cb
[52a5785]: https://github.com/driftsys/git-std/commit/52a5785
[63d02f6]: https://github.com/driftsys/git-std/commit/63d02f6
[0fa6925]: https://github.com/driftsys/git-std/commit/0fa6925

## [0.6.0] (2026-03-28)

### Features

- **git-std:** add --format json to bump, hooks list, and hooks run ([#62])
  ([afed2b0]), closes [#62]
- **git-std:** generate man pages and auto-publish to crates.io ([5c897a5]),
  closes [#192], closes #265
- **standard-commit:** add process commit detection and revert type ([c10accb])

### Bug Fixes

- **git-std:** remove duplicate 0.6.0 changelog section ([9ce1cc2])
- **git-std:** align hooks list output with spec ([ad29f1c]), closes [#113]
- **git-std:** harden pre-commit stash dance ([c8a6fcb])
- **git-std:** always allow release scope in lint config ([cb572b5])

### Refactoring

- **git-std:** remove result_line, unify with info ([166f874]), closes [#243]
- **git-std:** use neutral label for stable advance output ([7d2d7a8]), closes
  [#303]

### Documentation

- **git-std:** publish JSON Schema for .git-std.toml ([#61]) ([c9c0307]), closes
  [#61]

[0.6.0]: https://github.com/driftsys/git-std/compare/v0.5.1...v0.6.0
[afed2b0]: https://github.com/driftsys/git-std/commit/afed2b0
[#62]: https://github.com/driftsys/git-std/issues/62
[5c897a5]: https://github.com/driftsys/git-std/commit/5c897a5
[#192]: https://github.com/driftsys/git-std/issues/192
[c10accb]: https://github.com/driftsys/git-std/commit/c10accb
[9ce1cc2]: https://github.com/driftsys/git-std/commit/9ce1cc2
[ad29f1c]: https://github.com/driftsys/git-std/commit/ad29f1c
[#113]: https://github.com/driftsys/git-std/issues/113
[c8a6fcb]: https://github.com/driftsys/git-std/commit/c8a6fcb
[cb572b5]: https://github.com/driftsys/git-std/commit/cb572b5
[166f874]: https://github.com/driftsys/git-std/commit/166f874
[#243]: https://github.com/driftsys/git-std/issues/243
[7d2d7a8]: https://github.com/driftsys/git-std/commit/7d2d7a8
[#303]: https://github.com/driftsys/git-std/issues/303
[c9c0307]: https://github.com/driftsys/git-std/commit/c9c0307
[#61]: https://github.com/driftsys/git-std/issues/61

## [0.5.1] (2026-03-26)

### Bug Fixes

- **git-std:** use human-first messages in bootstrap output ([67386d6]), refs
  [#300]

### Refactoring

- **git-std:** use human-first messages across CLI output ([7f23198]), closes
  [#300]

[0.5.1]: https://github.com/driftsys/git-std/compare/v0.5.0...v0.5.1
[67386d6]: https://github.com/driftsys/git-std/commit/67386d6
[#300]: https://github.com/driftsys/git-std/issues/300
[7f23198]: https://github.com/driftsys/git-std/commit/7f23198

## [0.5.0] (2026-03-26)

### Features

- **git-std:** add bootstrap subcommand for post-clone setup ([8f4af3d]), closes
  [#294], closes #295, closes #296

### Bug Fixes

- **bump:** gate lock file sync on whether corresponding version file was
  updated ([#291]) ([0b78fa5]), closes [#290]
- **bump:** detect workspace Cargo.toml in lock sync via ends_with match
  ([7aac99e]), closes [#289]
- **release:** include Cargo.lock in v0.4.2 release ([a64f245])

[0.5.0]: https://github.com/driftsys/git-std/compare/v0.4.2...v0.5.0
[8f4af3d]: https://github.com/driftsys/git-std/commit/8f4af3d
[#294]: https://github.com/driftsys/git-std/issues/294
[0b78fa5]: https://github.com/driftsys/git-std/commit/0b78fa5
[#291]: https://github.com/driftsys/git-std/issues/291
[#290]: https://github.com/driftsys/git-std/issues/290
[7aac99e]: https://github.com/driftsys/git-std/commit/7aac99e
[#289]: https://github.com/driftsys/git-std/issues/289
[a64f245]: https://github.com/driftsys/git-std/commit/a64f245

## [0.4.2] (2026-03-23)

### Bug Fixes

- **config:** add version_files for workspace crate Cargo.toml files ([041e4a7])

[0.4.2]: https://github.com/driftsys/git-std/compare/v0.4.1...v0.4.2
[041e4a7]: https://github.com/driftsys/git-std/commit/041e4a7

## [0.4.1] (2026-03-23)

### Bug Fixes

- **hooks:** harden stash apply, restage exit check, unreachable, submodule
  guard ([#286]) ([7545fb2]), closes [#251], [#252], [#278], [#283]
- **hooks:** harden restage_deletions and deduplicate staged queries ([#275])
  ([0b86b3e])
- **hooks:** preserve staged deletions in pre-commit fix mode ([#273])
  ([f1a50b5]), closes [#268]
- **install:** handle unbound tmp_dir in cleanup trap ([#272]) ([24a6e62]),
  closes [#267]

[0.4.1]: https://github.com/driftsys/git-std/compare/v0.4.0...v0.4.1
[7545fb2]: https://github.com/driftsys/git-std/commit/7545fb2
[#286]: https://github.com/driftsys/git-std/issues/286
[#251]: https://github.com/driftsys/git-std/issues/251
[#252]: https://github.com/driftsys/git-std/issues/252
[#278]: https://github.com/driftsys/git-std/issues/278
[#283]: https://github.com/driftsys/git-std/issues/283
[0b86b3e]: https://github.com/driftsys/git-std/commit/0b86b3e
[#275]: https://github.com/driftsys/git-std/issues/275
[f1a50b5]: https://github.com/driftsys/git-std/commit/f1a50b5
[#273]: https://github.com/driftsys/git-std/issues/273
[#268]: https://github.com/driftsys/git-std/issues/268
[24a6e62]: https://github.com/driftsys/git-std/commit/24a6e62
[#272]: https://github.com/driftsys/git-std/issues/272
[#267]: https://github.com/driftsys/git-std/issues/267

## [0.4.0] (2026-03-18)

### Refactoring

- **git-std:** split cli/bump.rs into focused modules ([#232]) ([b567790])
- **git-std:** split cli/commit.rs into focused modules ([#229]) ([6f7edbc])
- **git-std:** split config.rs into focused modules ([3310a59])
- **git-std:** split cli/hooks.rs into focused modules ([#228]) ([ed8b4e8])
- **tests:** split large test files by tested concept ([#227]) ([3ee6c84])
- **git-std:** route all eprintln! calls through ui:: helpers ([#226])
  ([8d1d5b2])
- **standard-version:** split calver.rs into calver/mod.rs + parse.rs + bump.rs
  ([#225]) ([fbade38]), closes [#211]
- **standard-changelog:** extract rendering logic into render.rs ([0d2e48f])
- **standard-changelog:** extract link utilities into link.rs ([013820c])
- **standard-changelog:** extract build_release into build.rs ([78c7590])
- **standard-changelog:** extract host detection into host.rs ([796ad3b])
- **standard-changelog:** extract date utilities into date.rs ([7b61363])
- **standard-changelog:** extract model types into model.rs ([6489db7])

### Documentation

- update USAGE.md for release prep ([#255]) ([81f3641])

### Features

- **hooks:** add fix-mode prefix (~) with stash dance for pre-commit ([#197])
  ([db756a9]), closes [#197]
- **config:** add config list/get subcommands ([#237]) ([756f31f])
- **hooks:** add real-time visual feedback during hook execution ([#236])
  ([ba81961])
- **bump:** sync ecosystem lock files after version bump ([#233]) ([f4ab29d])
- **commit:** improve commit command output ([#200]) ([ad0e7d6])
- **standard-githooks:** enable/disable commands, .off shims, and install prompt
  ([f29ff70]), closes [#198]

### Bug Fixes

- **git-std:** replace Box<dyn Error> with anyhow::Result ([#224]) ([fe8d246]),
  closes [#203]
- **spec:** remove dead_code warnings in spec/support/mod.rs ([#223])
  ([1f89b39]), closes [#219]
- **commit:** fail fast with clear error when stdin is not a TTY ([#222])
  ([dc7062b]), closes [#201]
- **standard-version:** replace Box<dyn Error> with typed VersionError ([#221])
  ([5c768ba]), closes [#202]
- **git-std:** update help snapshot to remove self-update entry ([2adfa52])
- **git-std:** remove self-update test references after command removal
  ([7442f77])
- **git-std:** fix install.sh download URL, target names, and tarball extraction
  ([a56b5d6]), closes [#187]
- **standard-commit:** require scope in strict mode when auto-discovery finds
  none ([b2a57c1]), closes [#190]
- **git-std:** remove unimplemented self-update command and spec section
  ([b369b24])

[0.4.0]: https://github.com/driftsys/git-std/compare/v0.3.0...v0.4.0
[b567790]: https://github.com/driftsys/git-std/commit/b567790
[#232]: https://github.com/driftsys/git-std/issues/232
[6f7edbc]: https://github.com/driftsys/git-std/commit/6f7edbc
[#229]: https://github.com/driftsys/git-std/issues/229
[3310a59]: https://github.com/driftsys/git-std/commit/3310a59
[ed8b4e8]: https://github.com/driftsys/git-std/commit/ed8b4e8
[#228]: https://github.com/driftsys/git-std/issues/228
[3ee6c84]: https://github.com/driftsys/git-std/commit/3ee6c84
[#227]: https://github.com/driftsys/git-std/issues/227
[8d1d5b2]: https://github.com/driftsys/git-std/commit/8d1d5b2
[#226]: https://github.com/driftsys/git-std/issues/226
[fbade38]: https://github.com/driftsys/git-std/commit/fbade38
[#225]: https://github.com/driftsys/git-std/issues/225
[#211]: https://github.com/driftsys/git-std/issues/211
[0d2e48f]: https://github.com/driftsys/git-std/commit/0d2e48f
[013820c]: https://github.com/driftsys/git-std/commit/013820c
[78c7590]: https://github.com/driftsys/git-std/commit/78c7590
[796ad3b]: https://github.com/driftsys/git-std/commit/796ad3b
[7b61363]: https://github.com/driftsys/git-std/commit/7b61363
[6489db7]: https://github.com/driftsys/git-std/commit/6489db7
[81f3641]: https://github.com/driftsys/git-std/commit/81f3641
[#255]: https://github.com/driftsys/git-std/issues/255
[db756a9]: https://github.com/driftsys/git-std/commit/db756a9
[#197]: https://github.com/driftsys/git-std/issues/197
[756f31f]: https://github.com/driftsys/git-std/commit/756f31f
[#237]: https://github.com/driftsys/git-std/issues/237
[ba81961]: https://github.com/driftsys/git-std/commit/ba81961
[#236]: https://github.com/driftsys/git-std/issues/236
[f4ab29d]: https://github.com/driftsys/git-std/commit/f4ab29d
[#233]: https://github.com/driftsys/git-std/issues/233
[ad0e7d6]: https://github.com/driftsys/git-std/commit/ad0e7d6
[#200]: https://github.com/driftsys/git-std/issues/200
[f29ff70]: https://github.com/driftsys/git-std/commit/f29ff70
[#198]: https://github.com/driftsys/git-std/issues/198
[fe8d246]: https://github.com/driftsys/git-std/commit/fe8d246
[#224]: https://github.com/driftsys/git-std/issues/224
[#203]: https://github.com/driftsys/git-std/issues/203
[1f89b39]: https://github.com/driftsys/git-std/commit/1f89b39
[#223]: https://github.com/driftsys/git-std/issues/223
[#219]: https://github.com/driftsys/git-std/issues/219
[dc7062b]: https://github.com/driftsys/git-std/commit/dc7062b
[#222]: https://github.com/driftsys/git-std/issues/222
[#201]: https://github.com/driftsys/git-std/issues/201
[5c768ba]: https://github.com/driftsys/git-std/commit/5c768ba
[#221]: https://github.com/driftsys/git-std/issues/221
[#202]: https://github.com/driftsys/git-std/issues/202
[2adfa52]: https://github.com/driftsys/git-std/commit/2adfa52
[7442f77]: https://github.com/driftsys/git-std/commit/7442f77
[a56b5d6]: https://github.com/driftsys/git-std/commit/a56b5d6
[#187]: https://github.com/driftsys/git-std/issues/187
[b2a57c1]: https://github.com/driftsys/git-std/commit/b2a57c1
[#190]: https://github.com/driftsys/git-std/issues/190
[b369b24]: https://github.com/driftsys/git-std/commit/b369b24

## [0.3.0] (2026-03-17)

### Bug Fixes

- **ci:** replace deprecated macos-13 with macos-latest in release workflow
  ([3402c6c])
- **docs:** remove stray character in SPEC.md table ([1bde589])
- **ci:** pin cross to v0.2.5 for aarch64-musl builds ([792c7e8])
- **spec:** add missing snapshot files for patch and stable bump tests
  ([df36f45])
- improve error messages and diagnostics across CLI ([1337200]), closes [#67]
- **spec:** simplify changelog range snapshot for parallel test stability
  ([6ea2dac])
- **spec:** use flexible matching for changelog range snapshot ([239d000])
- **spec:** correct changelog range snapshot section order ([d8c8ad7])
- **ci:** use cargo install for mdbook instead of broken URL ([3f79092])

### Refactoring

- **bump:** re-extract finalize_bump helper with ui module ([58570e9]), closes
  [#128]
- add shared ui module for consistent CLI output ([8f837b1]), closes [#132]
- **bump:** extract shared finalize_bump helper ([5c34c72]), closes [#128]
- use thiserror for error derives in library crates ([32d89da]), closes [#133]
- **spec:** extract inline assertions to snapshot files ([6bd7149])

### Features

- add shell completions for bash, zsh, and fish ([9948c9b])
- **git:** replace git2 with git CLI subprocess calls ([#177]) ([213af52]),
  closes [#134]
- auto-discover scopes from workspace directory layout ([39c70ab]), closes [#72]
- validate calver_format at config parse time ([a7313cd]), closes [#124]
- **bump:** align patch scheme error message with spec ([5ebe5dc]), closes
  [#138]
- **bump:** implement --stable flag for creating patch-only branches
  ([3f6f623]), closes [#139]
- **bump:** implement scheme = "patch" for patch-only branches ([32111a7]),
  closes [#138]
- **hooks:** skip hook execution when GIT_STD_SKIP_HOOKS is set ([78bb445]),
  closes [#73]

### Documentation

- sync SPEC, USAGE, and README with current CLI ([3d0f36a])
- defer org-wide policies to driftsys/.github ([f498fca])
- add AI policy section to CONTRIBUTING.md ([eec0a62])
- replace docs.rs badge with user guide badge for binary crate ([a666bbc])
- add badges, book links, and documentation metadata ([6696f5d])
- move issue model to CONTRIBUTING.md, trim AGENTS.md ([cae0d4b])

[0.3.0]: https://github.com/driftsys/git-std/compare/v0.2.0...v0.3.0
[3402c6c]: https://github.com/driftsys/git-std/commit/3402c6c
[1bde589]: https://github.com/driftsys/git-std/commit/1bde589
[792c7e8]: https://github.com/driftsys/git-std/commit/792c7e8
[df36f45]: https://github.com/driftsys/git-std/commit/df36f45
[1337200]: https://github.com/driftsys/git-std/commit/1337200
[#67]: https://github.com/driftsys/git-std/issues/67
[6ea2dac]: https://github.com/driftsys/git-std/commit/6ea2dac
[239d000]: https://github.com/driftsys/git-std/commit/239d000
[d8c8ad7]: https://github.com/driftsys/git-std/commit/d8c8ad7
[3f79092]: https://github.com/driftsys/git-std/commit/3f79092
[58570e9]: https://github.com/driftsys/git-std/commit/58570e9
[#128]: https://github.com/driftsys/git-std/issues/128
[8f837b1]: https://github.com/driftsys/git-std/commit/8f837b1
[#132]: https://github.com/driftsys/git-std/issues/132
[5c34c72]: https://github.com/driftsys/git-std/commit/5c34c72
[32d89da]: https://github.com/driftsys/git-std/commit/32d89da
[#133]: https://github.com/driftsys/git-std/issues/133
[6bd7149]: https://github.com/driftsys/git-std/commit/6bd7149
[9948c9b]: https://github.com/driftsys/git-std/commit/9948c9b
[213af52]: https://github.com/driftsys/git-std/commit/213af52
[#177]: https://github.com/driftsys/git-std/issues/177
[#134]: https://github.com/driftsys/git-std/issues/134
[39c70ab]: https://github.com/driftsys/git-std/commit/39c70ab
[#72]: https://github.com/driftsys/git-std/issues/72
[a7313cd]: https://github.com/driftsys/git-std/commit/a7313cd
[#124]: https://github.com/driftsys/git-std/issues/124
[5ebe5dc]: https://github.com/driftsys/git-std/commit/5ebe5dc
[#138]: https://github.com/driftsys/git-std/issues/138
[3f6f623]: https://github.com/driftsys/git-std/commit/3f6f623
[#139]: https://github.com/driftsys/git-std/issues/139
[32111a7]: https://github.com/driftsys/git-std/commit/32111a7
[78bb445]: https://github.com/driftsys/git-std/commit/78bb445
[#73]: https://github.com/driftsys/git-std/issues/73
[3d0f36a]: https://github.com/driftsys/git-std/commit/3d0f36a
[f498fca]: https://github.com/driftsys/git-std/commit/f498fca
[eec0a62]: https://github.com/driftsys/git-std/commit/eec0a62
[a666bbc]: https://github.com/driftsys/git-std/commit/a666bbc
[6696f5d]: https://github.com/driftsys/git-std/commit/6696f5d
[cae0d4b]: https://github.com/driftsys/git-std/commit/cae0d4b

## [0.2.0] (2026-03-16)

### Bug Fixes

- **bump:** warn on system clock failure in calver date ([eb5fcee]), closes
  [#131]
- **bump:** address calver review findings ([b5c87bc])
- **bump:** address review findings from multi-ecosystem version files ([#122])
  ([e670128])
- **bump:** sync Cargo.lock after version update ([ee60541])

### Refactoring

- **hooks:** improve API consistency and extract helpers ([#116]) ([a14a669]),
  closes [#98]

### Documentation

- update USAGE.md and READMEs for current features ([9239f32])
- document calver tag return type rationale ([586082b]), closes [#129]
- fix collect mode terminology in hooks spec ([3a5e995]), closes [#112]
- update AGENTS.md and SPEC.md for current state ([701c904])
- allow org-level epic references in issue model ([51caef6])
- standardize issue model in AGENTS.md ([d32edd2])
- update merge strategy to merge commits for traceability ([5d7ae77])
- update merge strategy to merge commits for traceability ([b022c2d])
- add isolation and PR review guidelines to AGENTS.md ([027c9bb])
- allow standard-version crate to perform file I/O ([#107]) ([f2889b8])
- **bump:** add multi-ecosystem version file support to spec ([#95]) ([b9af904])
- add per-crate READMEs and streamline root README ([b3fd36b])
- fix inaccuracies across all documentation ([8761337])

### Features

- wire calver into bump, add changelog --range, integration tests ([97aafd7])
- implement calver, changelog --range, and release cycle tests ([#121])
  ([c169f16]), closes [#44], closes #54, closes #56, closes #57
- **bump:** add regex engine for custom [[version_files]] ([#118]) ([0ebc583]),
  closes [#103]
- **bump:** wire multi-ecosystem version files into bump workflow ([#117])
  ([5c1a05f]), closes [#104]
- **bump:** add text-based version file engines ([#111]) ([6b2bd6f]), closes
  [#100], closes #101, closes #102
- **bump:** add JSON version file engines for package.json and deno.json
  ([#110]) ([adca4cd]), closes [#98]
- **bump:** add pyproject.toml version file engine ([#109]) ([3be8c42]), closes
  [#99]
- **hooks:** implement hooks run ([#22]-[#28]) ([#106]) ([b28d51c]), closes
  [#22], closes #23, closes #24, closes #25, closes #26, closes #27, closes #28,
  [#29], closes #30, closes #31, [#32], closes #33, closes #34, closes #35
- **bump:** add VersionFile trait and refactor Cargo.toml engine ([#108])
  ([f4195a5]), closes [#97]

[0.2.0]: https://github.com/driftsys/git-std/compare/v0.1.0...v0.2.0
[eb5fcee]: https://github.com/driftsys/git-std/commit/eb5fcee
[#131]: https://github.com/driftsys/git-std/issues/131
[b5c87bc]: https://github.com/driftsys/git-std/commit/b5c87bc
[e670128]: https://github.com/driftsys/git-std/commit/e670128
[#122]: https://github.com/driftsys/git-std/issues/122
[ee60541]: https://github.com/driftsys/git-std/commit/ee60541
[a14a669]: https://github.com/driftsys/git-std/commit/a14a669
[#116]: https://github.com/driftsys/git-std/issues/116
[#98]: https://github.com/driftsys/git-std/issues/98
[9239f32]: https://github.com/driftsys/git-std/commit/9239f32
[586082b]: https://github.com/driftsys/git-std/commit/586082b
[#129]: https://github.com/driftsys/git-std/issues/129
[3a5e995]: https://github.com/driftsys/git-std/commit/3a5e995
[#112]: https://github.com/driftsys/git-std/issues/112
[701c904]: https://github.com/driftsys/git-std/commit/701c904
[51caef6]: https://github.com/driftsys/git-std/commit/51caef6
[d32edd2]: https://github.com/driftsys/git-std/commit/d32edd2
[5d7ae77]: https://github.com/driftsys/git-std/commit/5d7ae77
[b022c2d]: https://github.com/driftsys/git-std/commit/b022c2d
[027c9bb]: https://github.com/driftsys/git-std/commit/027c9bb
[f2889b8]: https://github.com/driftsys/git-std/commit/f2889b8
[#107]: https://github.com/driftsys/git-std/issues/107
[b9af904]: https://github.com/driftsys/git-std/commit/b9af904
[#95]: https://github.com/driftsys/git-std/issues/95
[b3fd36b]: https://github.com/driftsys/git-std/commit/b3fd36b
[8761337]: https://github.com/driftsys/git-std/commit/8761337
[97aafd7]: https://github.com/driftsys/git-std/commit/97aafd7
[c169f16]: https://github.com/driftsys/git-std/commit/c169f16
[#121]: https://github.com/driftsys/git-std/issues/121
[#44]: https://github.com/driftsys/git-std/issues/44
[0ebc583]: https://github.com/driftsys/git-std/commit/0ebc583
[#118]: https://github.com/driftsys/git-std/issues/118
[#103]: https://github.com/driftsys/git-std/issues/103
[5c1a05f]: https://github.com/driftsys/git-std/commit/5c1a05f
[#117]: https://github.com/driftsys/git-std/issues/117
[#104]: https://github.com/driftsys/git-std/issues/104
[6b2bd6f]: https://github.com/driftsys/git-std/commit/6b2bd6f
[#111]: https://github.com/driftsys/git-std/issues/111
[#100]: https://github.com/driftsys/git-std/issues/100
[adca4cd]: https://github.com/driftsys/git-std/commit/adca4cd
[#110]: https://github.com/driftsys/git-std/issues/110
[3be8c42]: https://github.com/driftsys/git-std/commit/3be8c42
[#109]: https://github.com/driftsys/git-std/issues/109
[#99]: https://github.com/driftsys/git-std/issues/99
[b28d51c]: https://github.com/driftsys/git-std/commit/b28d51c
[#22]: https://github.com/driftsys/git-std/issues/22
[#28]: https://github.com/driftsys/git-std/issues/28
[#106]: https://github.com/driftsys/git-std/issues/106
[#29]: https://github.com/driftsys/git-std/issues/29
[#32]: https://github.com/driftsys/git-std/issues/32
[f4195a5]: https://github.com/driftsys/git-std/commit/f4195a5
[#108]: https://github.com/driftsys/git-std/issues/108
[#97]: https://github.com/driftsys/git-std/issues/97

## 0.1.0 (2026-03-14)

### Features

- **bump:** implement version bump workflow with --dry-run support ([#92])
  ([d4747e2]), closes [#47], closes #48
- **changelog:** implement changelog generation ([#90]) ([9484fe7]), closes
  [#45]
- **commit:** add flag mode, --amend, --sign, --all, --dry-run ([d88750c]), refs
  [#16], [#17], [#18], [#19]
- **check:** add --format json and coloured output ([15f757e]), refs [#20],
  [#21]
- **commit:** add interactive conventional commit builder ([3775027]), refs
  [#15]
- **check:** add .versionrc parsing and --strict mode ([#86]) ([9fe82f4]),
  closes [#13], [#14]
- **check:** add --file and --range options ([#85]) ([a0c967f]), closes [#11],
  [#12]
- **check:** implement inline commit message validation ([21a7333]), closes
  [#10]
- **commit:** add conventional commit message parser ([3eda8a8]), closes [#9]
- **cli:** set up clap CLI skeleton with subcommand stubs ([e2bc22c]), closes
  [#2]
- **infra:** init cargo workspace layout ([de58038]), closes [#1]

### Refactoring

- move logic to library crates and organize CLI modules ([#93]) ([1dd8cfa])
- extract 4 workspace crates from git-std ([b6de59d]), closes [#9], [#10]

### Bug Fixes

- **bump:** support workspace manifests in Cargo.toml discovery ([0daad4c])
- **ci:** use workflow conditionals instead of shell if for Windows compat
  ([8809661])
- **ci:** use cross for aarch64-unknown-linux-musl build ([4e55a3e])
- **ci:** use musl cross-compiler for aarch64-unknown-linux-musl ([d9ee886])
- **build:** drop OpenSSL dependency for cross-compilation ([db03bbe])

### Documentation

- improve public API rustdoc with examples ([b65ee7d])
- add README and CONTRIBUTING ([#91]) ([598d816])
- **agents:** add zero IDE warnings convention and cSpell guidance ([3557f65])
- add README overview with workspace crates and spec references ([311ded0])

[d4747e2]: https://github.com/driftsys/git-std/commit/d4747e2
[#92]: https://github.com/driftsys/git-std/issues/92
[#47]: https://github.com/driftsys/git-std/issues/47
[9484fe7]: https://github.com/driftsys/git-std/commit/9484fe7
[#90]: https://github.com/driftsys/git-std/issues/90
[#45]: https://github.com/driftsys/git-std/issues/45
[d88750c]: https://github.com/driftsys/git-std/commit/d88750c
[#16]: https://github.com/driftsys/git-std/issues/16
[#17]: https://github.com/driftsys/git-std/issues/17
[#18]: https://github.com/driftsys/git-std/issues/18
[#19]: https://github.com/driftsys/git-std/issues/19
[15f757e]: https://github.com/driftsys/git-std/commit/15f757e
[#20]: https://github.com/driftsys/git-std/issues/20
[#21]: https://github.com/driftsys/git-std/issues/21
[3775027]: https://github.com/driftsys/git-std/commit/3775027
[#15]: https://github.com/driftsys/git-std/issues/15
[9fe82f4]: https://github.com/driftsys/git-std/commit/9fe82f4
[#86]: https://github.com/driftsys/git-std/issues/86
[#13]: https://github.com/driftsys/git-std/issues/13
[#14]: https://github.com/driftsys/git-std/issues/14
[a0c967f]: https://github.com/driftsys/git-std/commit/a0c967f
[#85]: https://github.com/driftsys/git-std/issues/85
[#11]: https://github.com/driftsys/git-std/issues/11
[#12]: https://github.com/driftsys/git-std/issues/12
[21a7333]: https://github.com/driftsys/git-std/commit/21a7333
[#10]: https://github.com/driftsys/git-std/issues/10
[3eda8a8]: https://github.com/driftsys/git-std/commit/3eda8a8
[#9]: https://github.com/driftsys/git-std/issues/9
[e2bc22c]: https://github.com/driftsys/git-std/commit/e2bc22c
[#2]: https://github.com/driftsys/git-std/issues/2
[de58038]: https://github.com/driftsys/git-std/commit/de58038
[#1]: https://github.com/driftsys/git-std/issues/1
[1dd8cfa]: https://github.com/driftsys/git-std/commit/1dd8cfa
[#93]: https://github.com/driftsys/git-std/issues/93
[b6de59d]: https://github.com/driftsys/git-std/commit/b6de59d
[0daad4c]: https://github.com/driftsys/git-std/commit/0daad4c
[8809661]: https://github.com/driftsys/git-std/commit/8809661
[4e55a3e]: https://github.com/driftsys/git-std/commit/4e55a3e
[d9ee886]: https://github.com/driftsys/git-std/commit/d9ee886
[db03bbe]: https://github.com/driftsys/git-std/commit/db03bbe
[b65ee7d]: https://github.com/driftsys/git-std/commit/b65ee7d
[598d816]: https://github.com/driftsys/git-std/commit/598d816
[#91]: https://github.com/driftsys/git-std/issues/91
[3557f65]: https://github.com/driftsys/git-std/commit/3557f65
[311ded0]: https://github.com/driftsys/git-std/commit/311ded0
