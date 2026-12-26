// Asks the Music app for its playlists. Run by apple_music.rs through
// osascript, which prints each answer as a line of JSON.
//
// With no arguments, one line for every playlist and folder. With playlists'
// ids, one line for each of those with where its files are, in its order.
//
// Only ever reads: nothing here sets, adds, deletes or plays anything.
ObjC.import("Foundation");

function run(ids) {
  const out = $.NSFileHandle.fileHandleWithStandardOutput;
  const say = (line) =>
    out.writeData($(JSON.stringify(line) + "\n").dataUsingEncoding($.NSUTF8StringEncoding));
  // Music answers "Can't get object" for a parent that is not there and for
  // any question about the contents of an empty playlist.
  const or = (otherwise, ask) => {
    try {
      return ask();
    } catch (_) {
      return otherwise;
    }
  };

  // Asked for in bulk, because each question is a message to another program:
  // one question for every playlist's name, not one each.
  const all = Application("Music").playlists;
  const id = all.persistentID();

  if (ids.length > 0) {
    for (const wanted of ids) {
      const at = id.indexOf(wanted);
      // Asked again by its place, so that a playlist deleted since the list
      // was read cannot have the next one's tracks brought in under its name.
      if (at < 0 || or("", () => all[at].persistentID()) !== wanted) {
        say({ id: wanted, total: 0, files: [] });
        continue;
      }
      const total = or(0, () => all[at].tracks.length);
      const files = or(0, () => all[at].fileTracks.length);
      say({
        id: wanted,
        total: total,
        // Not wrapped in `or`: a playlist with files that will not say where
        // they are is a failure to report, not an empty playlist.
        files: files === 0 ? [] : all[at].fileTracks.location().filter(Boolean).map(String),
      });
    }
    return;
  }

  const name = all.name();
  const kind = all.class();
  const special = all.specialKind();
  for (let at = 0; at < id.length; at++) {
    const folder = special[at] === "folder";
    const list = kind[at] === "userPlaylist" && special[at] === "none";
    if (!folder && !list) continue;
    say({
      id: id[at],
      name: name[at],
      folder: folder,
      parent: or("", () => all[at].parent.persistentID()),
      total: folder ? 0 : or(0, () => all[at].tracks.length),
    });
  }
}
