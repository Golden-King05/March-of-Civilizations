# Education

Everyone is at one of four levels of schooling: **uneducated**, **high school**,
**college**, **university**. "High school" stands for all of schooling to eighteen
(elementary, middle and high school, twelve years). Everyone starts uneducated
unless a scenario says otherwise (`start_share` in `assets/economy/education.csv`);
the 2016 campaign does, province by province, from who lives there and where
(see `docs/attainment.md`). Education is tracked per province.

## Schools

One building, the **School**, set to a level the way a mine is set to an ore. A
new school is a **high school** until it is set to something else. Setting it to a
college or a university needs a province to have graduates of that level already,
or a quarter of its people at the level below (`prerequisite`); high school has no
such rule. A school sells nothing: its specification is a good that only names the
variant.

## Students

- A school has **seats** (`seats` per school) and teaches whoever is a level below
  and looking for the next level (`seeking`: everyone for high school, some for
  the rest).
- Every year a share of its students equal to one over its **years** graduate and
  move up a level: a twelfth of a twelve-year school's students a year (a
  fifty-second of that each week).
- A vacated seat is refilled at once, so a school never has an empty year between
  classes.
- Students are not available for other work while they study.

## Teachers

A school's jobs are its teachers (`teachers` per school), drawn from its own
province.

- They must be a level **above** the school: college graduates teach high school,
  university graduates teach college, and university graduates teach university
  (there is nothing above it).
- Where a province has none, the school hires from the level **below** its own
  instead (uneducated people for a high school), and they count for less
  (`unqualified_teaching` in `income.csv`, 0.5 by default). As qualified teachers
  appear they replace the others. This also lets the first graduates of a level
  exist at all. *This is wider than your spec, which gave only high school this
  fallback; it is there so that a college or university can ever get started.*
- Graduates of a level a province did not have before are drawn into teaching
  ahead of other work: schools hire before everyone else.
- A teacher is paid a multiple of subsistence (`teacher_pay`). Schools are public
  and are never let go for want of a profit.

## Efficiency

Efficiency is teachers per student against what a full school needs, to a ceiling
of one, with unqualified teachers counted at a discount. An inefficient school
graduates fewer of its students each year in proportion. A school with no
teachers takes no new students and graduates none.

## What education does

Nothing yet beyond this. Jobs that need a level of schooling come next.

## Not yet

- Seeking for college and university is a fixed share, not yet driven by the jobs
  that want it.
- No migration: a province's teachers and students are its own people.
