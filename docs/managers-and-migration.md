# Managers and migration

## Jobs ask for schooling

Every kind of job has a **base level of schooling** its workers need, from
uneducated to university (`assets/economy/jobs.csv`). Anyone at that level or above
may do it. The level depends on the building, optionally on the good it is set to,
and on what the country knows: a mine dug by hand asks for the uneducated, one run
on electricity asks for high school, and one run by automated machine tools asks
for college. Rows are read in order and the last that matches wins.

Workers are hired from the people free in the province who qualify, the **least
educated of them first**, so that the educated are left for the jobs that need them.
Jobs that ask for more schooling are filled first, since fewer people qualify.

## Managers

Every workplace needs managers (`managers` per building in `buildings.csv`; schools
have teachers instead), and they must be **one rung above the workers**: a job for
the uneducated is managed by high school graduates, a high school job by college
graduates, a college job by university graduates. A university job has nothing above
it, so its managers are university graduates too.

- A workplace hires managers as soon as it has workers, in proportion to the people
  it has to manage, at the same pace it hires everyone else.
- Where there are none of the right level, a manager from the workers' own level
  will do, counting for half (`unqualified_managing`), and is replaced as soon as
  someone of the right level is free.
- A workplace with managers short loses output: it keeps `unmanaged_output` (a
  quarter) with none at all, and the rest in proportion to the management it has.
- Managers are paid `manager_pay` times subsistence, are people like any other, and
  come out of the province's own people. A workplace's productive test counts what
  its managers cost.

This is what gives schools their use: a country of uneducated people runs its farms
at about 62% until it has high school graduates to manage them.

## Migration inside a country

Two economic reasons, and only these. Out-of-country migration and the social
reasons are not here yet.

1. **Jobs.** A person with no job, not in school, in a province with no job for
   their level of schooling, may move to a province that has jobs for them and not
   the people to fill them. They qualify for jobs at their own level or below, and
   are counted against jobs at their own level first.
2. **Schools.** A person looking for the next level of schooling in a province with
   no school for it may move to a province that has a school with places free.
   That is why not every province needs a university. A graduate who would find work
   at home moves back for the first reason.

Migrants take their schooling with them. Province populations are the truth, so the
move is made to them and to each province's schooling; the country's total does not
change.

### Gradualism

Migration is a slow drain, never an exodus. A province with few opportunities loses
people steadily: West Virginia has been losing population for decades and is nowhere
near empty. So only a small share of those who would move set out each week
(`job_migration`, `school_migration`), nobody moves beyond the openings there are to
receive them, and a province can lose no more than `max_departure` of its people in
any week for any reason (0.05% a week, about two and a half per cent a year, by
default). Moves of less than one person are not made, and no province is emptied.

### Not yet

- Every province of a country is as near as any other: no distance.
- Nobody moves between countries.
- The social reasons for moving.
