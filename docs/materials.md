# Lumber, steel and glass

Buildings that turn what is felled, dug and smelted into what other things are built from.

```text
forest ──► lumber camp ──► wood ──► sawmill ──► lumber
iron mine ──► smelter ──► iron ──► industrial mill (steel) ──► steel   (with coal, or electricity)
quarry ──► sand ──► kiln (glass) ──► glass
```

## Sawmill

Its one building subtype is **lumber**: six tenths of a unit from a unit of wood. Two choices of production method:

* **The saws:** pit saws (plain), water-powered, steam, electric band saws, computer-guided sawing.
* **Seasoning:** air drying (plain), kiln drying, pressure treating, engineered timber.

## Industrial Mill

Heavy industry on a great scale. Its building subtype says what it turns out; the first is the **steel mill**: 0.85 of a
unit of steel from a unit of iron, burning coal. Two choices:

* **The furnace:** crucible steel (plain), Bessemer converters, open hearth, electric arc (electricity in place of
  coal), basic oxygen, continuous casting. The better ones use limestone as a flux.
* **The alloy:** carbon steel (plain), manganese, tungsten tool steel, nickel and stainless steel. Each makes more (a
  better steel is worth more of the plain kind) and uses a metal that had no buyer before.

Every method beyond the plain ones has to be built (`docs/production-modes.md`).

## Kiln

Its first building subtype is the **glass kiln**: 0.7 of a unit of glass from a unit of sand. Two choices:

* **The furnace:** clay pots (plain), regenerative tank, gas-fired tank, electric melting, float glass (on a bath of
  tin).
* **Finishing:** by hand (plain), cast plate, drawn sheet, lead crystal, laminated safety glass.

## Who buys them

* **Households** buy steel as one of the metals of **metalware**. What a home is built of goes into building it, so
  they no longer buy lumber on its own.
* **Dry docks** have a new choice for the hull: *sawn frames* (lumber) for wooden ships and *steel hulls* (steel) for
  metal ones, each building more ship.
* Like flour and bread, they are **wanted only once made**: before anyone saws or makes them, households do not ask.

## Not done yet

* Building things still takes only money and labour, not lumber or steel. That would give both a much larger market.
* The 2016 start has neither building: countries build them.
