# Education

Everyone is at one of four levels of schooling: **uneducated**, **high school**,
**college**, **university**. Everyone starts uneducated unless a scenario says
otherwise (`start_share` in `assets/economy/education.csv`).

## Schools

There is one building, the **School**, and it has a variant for each of the three
upper levels, the way a field has a variant for each crop. A school is set to
high school, college or university education. Each of those is a service good
(`high_school_education`, `college_education`, `university_education`) that the
school delivers into the market, so a school hires teachers and fires them by the
same productivity rules as any other workplace (see `income-and-tiers.md`).

## Moving up

- Only people one level below can be taught a level. Nobody skips a rung, and a
  university with nobody at college to teach teaches no one.
- The demand for a level's education is the people at the level below, times
  `appetite` (the share of them seeking it each week), divided by
  `learners_per_unit`.
- Each unit delivered, up to the units wanted, moves `learners_per_unit` people up
  a level. Nobody moves more than one level in a week.
- Schooling is a public service for now: it does not draw on a class's budget.

## What education does

Nothing yet. The levels are tracked and shown in the Market panel, and the rest of
the game does not read them. What a level is worth in wages, jobs and productivity
is still to be decided.

## Not yet

- Education is tracked per province (a school teaches the people of its own
  province); the country's figure is the provinces' summed by population.
- Teachers are ordinary workers, drawn from the school's province, with no
  education requirement of their own.
