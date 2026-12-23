# Factory composite bank

Gap G4 in `docs/pivot/composite-catalogue.md`: factory composites need stable identities and
a read-only home next to the factory sounds.

## Ids and versions

- A factory definition's id is `kabl.<name>`, where `<name>` is lowercase ASCII letters, digits
  and `-` (at most 64 bytes). Its version is a positive integer. `kabl.space` v1 is the first
  version of Space.
- Both come from the file's place in the bank, `<name>/v<N>.json`, so they are the same in every
  load and every process. `v01.json` and `v0.json` are ignored, as is anything else that does
  not fit the pattern.
- The root composite inside the file must carry the same definition
  (`"definition": {"id": "kabl.space", "version": 1}`). A file that disagrees with its path is
  refused when inserted, with a message naming both.
- User definitions keep their random ids (`kabl-<pid>-<nanos>-<n>`). Publishing refuses any id
  containing a dot, so a user id can never equal a factory id and publishing can never write
  into a factory definition's folder.

## Read-only

- `composites::publish` refuses a definition whose id starts with `kabl.`: an inserted factory
  instance cannot be published as a new factory version, wherever the user library is.
- Factory definitions have no rename or delete; the UI never writes to the bank. User
  definitions can be renamed and deleted (see Insert, rename and delete below).
- An inserted instance is an ordinary embedded snapshot (D09). It can be edited in the patch;
  its definition stays `kabl.<name>` vN, and it never changes when the bank does. A patch that
  embeds `kabl.space` v1 keeps v1 when the bank later ships v2.

## Where the bank lives

`KABL_FACTORY_COMPOSITES_DIR` if it is set and not empty, else the first of these that is a
directory (`docs/windows/PATHS.md`):

1. `<exe>/../share/kabl/factory-composites` (the Linux package layout; Windows:
   `<exe dir>\share\kabl\factory-composites`);
2. Linux: each `$XDG_DATA_DIRS/kabl/factory-composites` (default `/usr/local/share:/usr/share`);
3. the source checkout's `composites/` (a development build);
4. Linux: `$XDG_DATA_HOME/kabl/factory-composites`;
5. Linux: `~/.local/share/kabl/factory-composites`;
6. Windows: `<Program Files>\kabl\share\kabl\factory-composites`.

4 to 6 are where kabl's installers put the bank; a plugin needs them, since the running program
is the host's.

`packaging/linux/package.sh` copies `composites/` to `share/kabl/factory-composites` next to
`share/kabl/patches`, and `install.sh` installs and uninstalls it the same way. The name is not
`share/kabl/composites` because, installed under `~/.local`, that folder is the user's
composite library (`<user root>/composites`). With no bank, or an empty one, the Composites
section's Factory group says the bank wasn't found and the user library lists as usual.

## Insert, rename and delete

Composites are found and inserted in one place: Sounds → Library → Composites (the side
rail's "Insert from the library" button opens it). The list has a "Factory" group, then
"Your composites" (`<user root>/composites/<id>/v<N>.json`), one row per definition id with
its newest version; the browser search matches the name, the description and the module kinds
inside. The selected composite shows its name, description, exposed controls and a version
picker (newest first, every version reachable); Insert adds an independent embedded instance
of that version to the open patch with `composites::insert` and returns to the rack with it
selected. Publishing (the composite's tools in the rack) lists the new version at once.

A user file is listed like a factory file: its root definition must match its folder and file
name. A file that does not (a malformed file, a stray name, a folder named like a factory id)
is listed under "Unreadable" with its path and the reason; nothing is hidden.

User definitions only:

- **Rename** rewrites the root composite's `name` in each version file and nothing else; the id
  stays. A name another user composite already has (case aside) is refused.
- **Delete** asks first, then removes every version file and the folder once it is empty.
  Instances already in patches, the open one included, keep working and saving: each embeds
  its own snapshot (D09).

## Adding a definition

1. Build the composite in a patch and publish it (Composites → "Publish a new immutable
   version"), or export it as a package.
2. Copy the file to `composites/<name>/v1.json`, or the next free `vN.json` for a new version.
   Never edit a released version: patches already embed it, and a new behaviour is a new
   version.
3. In the copy, set the root composite's `definition` to `{"id": "kabl.<name>", "version": N}`.
   The root is the composite named by the package's `root` field.
4. Run `cargo test -p kabl-ui --test composites_factory`, and open Sounds → Library →
   Composites in the app to check that it lists and inserts.
