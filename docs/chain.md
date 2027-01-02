# The delegation chain's client

`bmo-chain` is how a unit asks the account service's delegation chain (the web console's `docs/accounts.md`,
「The delegation chain」): the platform, then the organisation's units, then the person, each link saying a kind's
value or handing it down. The account service keeps the chain and judges who may write a link; the client asks it
and reads what it answers, the same way in every unit.

## What it asks

- **A unit's chain** is the service's address, the service token, and the unit's own name, which every kind it
  declares and every value it writes names as the unit that declared it. A unit that names no address asks
  nothing, and `named` says so. A unit holding a key of its own hands it to `keyed`, and every ask of the chain
  and of `check_caller` then carries it in `Caller-Key` beside the token.
- **Its kinds are declared** with `declare`, each the unit's own body for it, `PUT /chain/kinds/{key}`, its
  `declaredBy` set to the unit's name. The first refusal or failure is the error.
- **A kind is resolved** for a person or a unit with `resolve`, `GET /chain/kinds/{key}/resolve`, and reads as one
  of three: resolved, with what the links said as the service answered it; undeclared, the service knowing no
  such kind; or nothing, the subject not standing on the chain. Any other failure is the error.
- **A link is read and written in a caller's name:** `entry`, `write_value`, `write_delegation` and `write_rules`
  carry the caller's key as `Owner-Key`, so the chain itself judges whether the caller reads or writes that link
  and whether a lock above withholds it; a value carries the unit's name as `Declared-By`. Each answers the
  service's status and body whole, a refusal among them, never an error of its own. `read` reads any other path of
  the service, in a caller's name where one is named.
- **The error of a call that did not reach the service,** or whose answer does not read, says every cause beneath
  it, as a refused connection or a timeout.
- **What an answer holds** is read with `flag`, a resolved flag's value or the fallback the unit names, `units_of`,
  the units on the subject's path, farthest first, and `path_of`, every link of the subject's chain, top first.

## What it leaves to the unit

- **Which kinds it declares,** and their words.
- **What an undeclared kind or an unreachable service means:** a unit may declare its kinds again and ask once
  more, refuse, or go on as the chain had said nothing.
- **The value that stands where the chain says nothing,** which the unit hands `flag` as its fallback: a unit
  that guards what a person may do names the refusal, so nothing is allowed that the chain did not allow.
- The client keeps nothing between calls: every judgement asks afresh as it acts.
- **Which road a call travels,** as `docs/contract.md` states it for the two chat libraries: a unit on the same
  machine as the account service hands `with_road` the road of its transport, and every ask then travels the
  service's socket beside its port where one stands; by default the address carries the call as written.

## The relations a unit designs

- **A unit's own design is written as relations,** the grants no person gave: a unit calling another, everyone
  reading a health route, the console acting for a person. They stand in the unit's `relations.toml`, each
  `[[relation]]` with `subject`, `relation`, `object` and `why`, read by `read_designed`; a line with a field
  beyond those, or missing one, is refused.
- **A right on another unit's object is a request** the unit writes in the same file: `subject` is itself,
  `service:<namespace>`, and `object` what it needs, an object or a slot's facet, `<slot>:<facet>`. The object's
  owner opens it with the same relation on its own object: `subject = "service:?"` for every unit that asks, a slot's
  facet for every unit that asks for that facet, or `approved:<slot>:<facet>` for one an administrator allows once;
  an object ending `:?` takes the asking unit's name. A request nothing opens is kept and gives nothing
  (bmo-web's `docs/accounts.md`, 「Relations」). These subjects are a declaration's alone.
- **`declare_relations` sends the whole list** to the account service under the unit's key, `PUT
  /relations/designed` with `Caller-Key`, replacing what the unit declared before. A service not reached or failing
  is `declare_when_answered`'s to ask again after a pause the unit names; a refusal is the error, since asking
  again does not change it.
- **The unit's key** is the file `env/identity/<namespace>.token` of the data root, read by `identity_key`, or from a file a unit's settings
  name by `key_file`; the data
  root is `data_root`, `BMO_DATA_DIR` or `~/.local/share/bmo/data`. A unit says a called service's refusal of its
  key once a process with `Retried`.
- **`check_caller` asks what the unit behind a key may do:** `POST /callers/check` answers the unit the key belongs
  to, none for a key the service does not know, and whether it holds the relation on the object, for a person
  `user:<id>` also whether it acts for them and they hold it. **`check_caller_retried`** asks the same under the
  unit's own key and, where the service refuses the call 401 or 403, once more without it, telling the unit that
  it did; any other failure is the error, and nothing is read as allowed.
- **`check_caller_when_answered`** asks again, for at most ten seconds, while the service is not reached or fails
  5xx, and tells a check left unanswered from one the service refused.
- **A unit's answer says its key was taken** with the header `Key-Taken`, and a caller makes a call again under its
  old token only on a 401 or a 403 without it (`refuses_key`), saying so once for each call shape (`call_shape`,
  `OldTokenLines`).
- **`opens_to_anyone`** says whether the unit's own lines give a relation to `public:anyone`, so a route open to
  everyone, as a health route, is opened from the unit's file with the account service asked of nothing.

## What attaches

A service's attachment, the owner records and following them are stated in bmo-app-sdk's `docs/attach.md`, whose
client is that repository's `bmo-app-attach`; this library carries none of it.
