// Runs the saved site from any folder: the app sees the address it was rendered for, its links open
// the saved files, and the feed reads the saved replay.
(() => {
  const dir = new URL(".", location.href).href;
  const page = new URL(window.ATLAS_PAGE, "https://atlas.invalid");
  const mints = ["26fF1MMy3w1m2VniEcGDX1W9a2bUG412LsSWgERQpump", "2V1VcRwbu9qpdfApnZ8iMwX8dTjZJK8eRy55jR5Upump", "2j5SaS7xy776qCBpyPQbZjyQSAtKiFgrwjfErthnW2ZM", "31k88G5Mq7ptbRDf3AM13HAq6wRQHXHikR8hik7wPygk", "38M2z4UCfZEkUHFzD48vhKQhFhNyRGto8pZbLjNipump", "3yzBzrZ3R2169jLgUqrcDu9yMRKFQSG3fBsX6i2wLk8N", "4CxjZyMNoF1p6eXHXHv1TWpS2X47CuUmLwtGe18spump", "4QLtYBzQ37wFjtQoiQV9VEwTC5z2nQChvPk3v416pump", "4it4auVMDWy5Bf4VhvYPhfV4LERvei5sTmyeKm5fj1Ru", "4nudep46jxo3zfFX17dtVGDSrw2PGGHuVioxXLbypump", "4ucrqpAKLTXC9k6MHJqagUFH8wcYYkZjDj24TWXipump", "4vMsoUT2BWatFweudnQM1xedRLfJgJ7hswhcpz4xgBTy", "5UUH9RTDiSpq6HKS6bp4NdU9PNJpXRXuiw6ShBTBhgH2", "5dvXTZ5qwgafnHtwu3Ls3QrWx1U4LQsFeCuJgkk4QEC6", "6GmAFSYs4gk3FDao5FzzySQpPZaWsa4rUJHacpMpUNgx", "6SjiDj8z9BrMdUCiYAYbJ4pqGM2ofpgWpKd8fuTG1qu8", "7Eeq12NqvPjt7Xxm5d9jXQPHCLFEAnrMVS5zNVbvSTNK", "7HgfXftRBBqsYtAEYcqjGLQrNJLL6Tww9ek4rE3Apump", "7aCg2YCRuUgi8DWbwofqXjvhUdhsx6V3hMc2Dturtogi", "8MLPKrzMWioowMy24b4LqUmDx1tSWiBv125fvCVMpump", "8RNUw4N655VSrZKuhGdywhbSMDTrheguFPfxbpE2NZHQ", "8TiMkgvsrat9tM2esko8zVTt99LZLpefUM4SnZaziXaQ", "8nnaeWCw8mUypcGAgbmSuzAT85uWx4UN12adDrMhXrGF", "8qaUqpEvLPLL7Yy8Qrh9U3Bm2XfQgaHRRSc3iDe7pump", "9BB6NFEcjBCtnNLFko2FqVQBq8HHM13kCyYcdQbgpump", "9PR7nCP9DpcUotnDPVLUBUZKu5WAYkwrCUx9wDnSpump", "9cRCn9rGT8V2imeM2BaKs13yhMEais3ruM3rPvTGpump", "9hjBLBrc7WZW2H8UQvBAvG5WiTZotXUv2Bdcn4f4pump", "A1t2UviBYwyfYZDJyKY2W6Td8ritgsCriUDuNaAQN49S", "ANvsL4A6tJKAXJsPg7XVSHQA7KYmFcpW42jPuhVtpump", "As3rxG4S3zAfWiKfxdJmZNP2YERkif94yio9MZ7Jpump", "Ax8PSfCXxmxb8C8kYTzN5CPpTe6PyeZfFf8rrXNCjupx", "B9uCnVsbgEdwC1fqucTeM4uGuice9iXAsoc5UfB1moon", "BZLbGTNCSFfoth2GYDtwr7e4imWzpR5jqcUuGEwr646K", "BjcRmwm8e25RgjkyaFE56fc7bxRgGPw96JUkXRJFEroT", "BofHxrcqaKXaCZKxXdA5zgreQRr1Y29ruX3tgUvZzqDw", "C5xph2yL6gMdxmuLGxJBkGpmuDFfyi5fqkBNhvL6pump", "CEiGQGYpAtgP6X6RSusNg17UBEAYgWBnzsNegLyTETCH", "CM65K38bqGePYkNQBjGRRDYMhyxgh9xTQg2HPQTFpump", "CUg7AzWL5p8imZVqqdjEPgRhUsXAkBMW5JxkSJ9fpump", "CUoV4CpCXRa7jwQGNyVSLLVhGNhWRW1Qtw8r4zPALyi5", "CiYjMv6g6QvsAExDtdpcHPraCcZPRNu28Fad4ekEETCH", "DEW9dSN6QpWyNthphCpMmAbZP1Q4cEKR9xQXAri98WDP", "DL5ArTF4A4oMgXS2H5BQn8PBJGvUGeVy3gCjxKz5pump", "E4KkMBqEpJbiD8bpifZu2JXKaLorMSHYFzMZY1fmpump", "GM8EysYT8NRSsoULdeYShbRsUdhoUoiB9EN4eW3YETCH", "GTBxUiw6wJdmmkCGZgRHLyYxqu1vG4KtRpeox6yDpump", "GXjSWDoMQkDEbhon9ALxz8chUUsVKg3x8V3NajjDpump", "GeGrjnLfeHs5snvTRrVZMcHjtKbceiZ5iLa2m8Uvpump", "GiYwkZAXpDUchfUersLz29o6MxbLTBdGXu7rQa9Vpump", "GocXFZi8bRbybVKwC6AwbDJFYba5e4XrN7Yeorbupump", "GypF641gjmrUcpq7yUscUpqNQa1UVP6fJ8aYAttQiGmT", "H23JNBNuqta89icum8DBu7m6LYwMj6xqosEQqywhjxQF", "HBoNJ5v8g71s2boRivrHnfSB5MVPLDHHyVjruPfhGkvL", "HLXa8TgMpY2Q3FCHDRHuYteAgF12H2aeSeweSr72pump", "HQ7DaoiUxzC2K1Dr7KXRHccNtXvEYgNvoUextXe8dmBh", "HTmQz7My6MehV7bjhJ6jde8nDND1yvsz68d24LP7YgUQ", "HcRLc9VDgjLeK154xDawfb1dmVJ98DoSqcwTHGqiDeJR", "Hjowfpq28LnSRuAcykQbzjrdgiUvsk8d9X7vXVGnpump", "Hmeju3J16Cbx1D6snGFNDGTV32AS9TYPaXyVYHBqpump", "HqFoA2qVsNuVfLpv54W7FT9SPQprvN6pzbE9oSXDMP7f", "KMNo3nJsBXfcpJTVhZcXLW7RmTwTt4GVFE7suUBo9sS", "LSTxxxnJzKDFSLr4dUkPcmCf5VyryEqzPLz5j4bpxFp", "MEFNBXixkEbait3xn9bkm8WsJzXtVsaJEn4c8Sam21u", "METAwkXcqyXKy1AtsSgJ8JiUHwGCafnZL38n3vYmeta", "PRVT6TB7uss3FrUd2D9xs2zqDBsa3GbMJMwCQsgmeta", "WENWENvqqNya429ubCdR81ZmD69brwQaaBYY6p3LCpk", "h649hRTwuLGWh68BzEq8EZqburVdLoiX8ckRcV3pump", "ha68T7h2TvfgyeUpo18nXrfg5s5ZozmFWJ8zrskbpHS", "x95HN3DWvbfCBtTjGm587z8suK3ec6cwQwgZNLbWKyp"];
  const arbs = ["38eFiGTXMndT", "5ZsKSLHj9sPm", "39RicD7RbUSW", "2DuiAwKRHtV8", "4gD24chxdGjr", "5rCjyMqBKi8m", "285kv8Ug4Mt5", "5BEWwpnBxtGp", "3QSB1So9JTGH", "1M5m8G35o148", "2eNBqPgVsZp3", "XcXZsDY56SgF", "4qr3aLif8uPM", "4SDpS41YeoQP", "5rLu4qMSPcmZ", "39HPhB1H76HH", "rSxv8e5iiy6W", "4DArE6mnCNQh", "21Ue3n9YFAJE", "3sWD9oNrpyQ2", "3jd8b6eZcCAL", "5JDxzzKMAUAa", "4wuCt5fpRAFW", "3kmKkVEbMskP", "agFkQPxo96cR", "37QriRBPyE54", "551t5csUKyEx", "5xesphV3Qmcy", "54GummRgbuUd", "64xquSt4ywtJ", "sBdiLw5i1M9H", "3BNj9mMC4DjH", "hvm65rbq2YL9", "CGW7HUiqkwVG", "41Q1zXg581ce", "4QJGWFdXtbS2", "45ZAat7G1zNc", "2AnCXqsy3DiT", "36UjhQydDyUm", "39X9BAeDgyxx", "4eJMDFNArnnw", "LrXYwBSeDzAD", "2dRU769ZN4EK", "4y27ibgtmfgV", "3zh5MK9k22XN", "4hRsxjEkMdae", "1FLEXPbKiim8", "4KSekzCNhocm", "4v6Ft4AiXiWx", "4QkU4gSgCji2", "5RV4EUuBty9f", "4qVzxPU7VPn1", "4T7DmwJEqFp4", "5cMZpTVH9ZxX", "2JqEMdWCB7Tm", "2fSJ5dRcECxZ", "2k5PZH1kx1GW", "62bDFiNmJdBr", "4Td5pn4EXnCP", "43sVqAXojH5t", "4uUW4hpXmmDk", "i9Ffi37wjx6x", "2vs5DQa9yQuW", "3nhCK5hyVwqi", "2PRkhw8hBCto", "4taBvgdSS9v8", "45Gpxp4kdzLt", "23qVZmu8sNLJ", "2yQh62fHB3vG", "4qvnYgSLL2Kh", "5C9Hkgk7zWYT", "22TQE9MqWRSj", "5TndBVGokvRP", "2KQd7Zn7Hms5", "S6FHEDBcwEa1", "2hKdq435HXeH", "2c1um8nugpSu", "44mMUYZExetx", "29Y9R7DTccYD", "33wP1P18qDDs", "3cjqDc5s984q", "5fqzbLS7uoaL", "3vWx9pdZuS4Z", "quSNsvzXuGAb", "28NGPemNedxe", "4iaS2tLRZbqM", "3PcfVEaqhGhD", "3t4Nw7YQHKD7", "26ME1E7VXrgg", "4rxroFSNVTKe", "bViLmKDubxXt", "5Xd86prfN77J", "4KQCfHa8kc4f", "3JTdnVDVkXsL", "5pjEcq4Qfs6M", "2WEZJMkW9dp7", "5CVGoyiDPybd", "3efwJurhj5i8", "25edNXxn87V6", "3TXaWr9gbYAQ", "3HLCVtHzyxrU", "3AhRWJoker28", "2SE2MrbWDyV7", "2FcuvNjFa6kt", "3uhhAs7rYqrK", "2KjwY2hoPHNJ", "52vBanGsBVqs", "2D55PDGPcmvT", "zRCZqdknTLWo", "3DQjJp4Q39RM", "KvK6CUHfMF1o", "4reUHG24kBg7", "5irkYq7te87D", "4nK1LJ88M76D", "3oeyMa7zwjiY", "38hckxEeaLBa", "28N2wu6BkKLN", "3RkYm7JumRN5", "4KhEo6NMnQns", "4rT2h1K4YVSd", "5m1jhfPLtUde", "467EaeD8feqH", "3urEDNqu1Nok", "4k5S4Ev7dk4T", "5mZxz5c1TBSh", "638KNP51EZij", "2yy3TVofCngM", "3oHMcXxDM2Qm", "q1VNYZrH29gb", "4YRQgi3gubPM", "5MdBbaj9pNkx", "9vKVW6GPcYXR", "5JQ4CRJG8Rom", "5VTp58a5yJXE", "3YHN1HYT5ebR", "2XbAFQdtiZqD", "3v8Rgnk4XX4F", "GSfhcz9QxYJR", "33DJAuJxSYR6", "33G3KsmCnAbB", "5uMQFzzqtrDE", "5hg5nYuXgqPm", "2RkjLZcciF5u", "3bzKknapFs3M", "5vx7t4nQaC9m", "GmTNCQVNQMPe", "4mMgGVZKnoTn", "25Ag64AdypbG", "5iaRZmPsKLFJ", "fkqXWSz2bvt9", "66h1wM5XGmpp", "4fBgyt7cPdBw", "2KuoepFgdFgK", "2Pc4adsrbBNK", "44CVdrLMZTb9", "TC9hV8kegM2G", "3r3i9mKLTug8", "4YQSkCWKQBdm", "3gRuTjZtFMGe", "3E2RSaugnkkB", "2CuXWrDzBFDD", "4YY69i8buYpN", "4tDCDwfRZmbc", "4YWrKE1uhABj", "59bWL1LDEEWf", "3J7fteoJNGrz", "24vEmRFhaPAZ", "4pMfbM2HPWvt", "52rQuFRTYB2u", "5JMwS1vRAVnj", "3uqr5R8usp4b", "2zUtXY8Mk3A5", "2NTs7tDmXmQF", "3iNSgdbyUyzF", "4ga7qsFWpb2g", "2pmJxW6BMvJL", "3sAvnL4YZvxV", "4mKksLBn3Y14", "5HxpQk7VBs6t", "1oukFxkY8V2K", "59eB959xoWKV", "4w5QEGGanmhj", "3xLm55VpSMAj", "32ZGoQjKtvBD", "5NDwcdZyn6BR", "5RHeMBjZdUcs", "5eatKJ9GA44n", "4zacPF6UibMf", "2FFofzUmmURT", "2oo3dzfWAnAi", "5LmPkhQSiCkm", "3ihCb1yJG7uY", "4BYrsYcQwG3c", "2vZXEojYAvVF", "5HgRHLFhYg5g", "2CS2xVrDGE59", "4rukgAFH8M6P", "2hRxo7cU9soc", "43SqYPucn6KT", "5NhcdAMPhVY3", "4DXLRgNgYMG9", "3PbZMxF11qmR", "3ni116xAJeLD", "4P5YRpEaWJPh", "3p84qX3SVpg3", "pmwxgrVHLEEJ", "49p8pEf5JG8v", "3YQyQe1UrUq6", "2rLTgEKdqLK1", "5YKCN3WJnW1H", "3SjGfsNMoXhH", "5FvKS9KkmHvQ", "jWaESuouZwFY", "2mtmGtB17B3h", "3LZoXUpE6beY", "3BMY2KXTYog2", "5u8eu4mbU2Ju", "4GQP7ZXtedKi", "3qXK1chg2tMu", "3qU1z5puKvH4", "5aM2QbEwdNQB", "2gCYQihKz5FR", "Sm9PzMCLmpKW", "C7hJf9WYoy2m", "66VF7DBLX4be", "BcY65cpk1pzm", "2caVzpJuSo9n", "32Q6ah16K61B", "3hvFnu1xZPG9", "3fVHx3Yq7SHi", "3nVMcrRuBrZB", "8jPwXas37cyv", "4w3La1hC4mYU", "3K96QeBMyaRr", "3xrPTXHEuNZR", "4fDsuhphFAVF", "Pf8arEz4PVEY", "2M9Cgo83c1XF", "4ceCqgvcoMwj", "27DJGpfq9bud", "2H11w4dy7AoV", "CtQat4rFQgBg", "3cMPPToM9Kkp", "5gi9oEs1Zycs", "4BWAGn6FCqpL", "LaQoTGyHYPWs", "2H9k2sCRdnSV", "4c7vA3fYxYTt", "4jx54cKKcSsK", "2oDVLbHu3NSC", "2H38d1UbVkNw", "48AYPPerXncE", "2tULnnzPGrrG", "2RvFoveKbXJ3", "2WMtqnqQTCYy", "3TRaLK8HAYyh", "3BVjcnA267NM", "Gt8kXZswRY5G", "4M6U9ByCbLS6", "MeUKAkWyZWQ4", "esj9LhtpFKWV", "3QK6tZpbrFEm", "5u8gexrKhBee", "5NK8Secdz26A", "2QT2zsxFNCwo", "7QhD69HnaDJz", "3iEjhsUXjbQ5", "4cxQLHhscgLo", "4p6rmhANXEMz", "bcD35qzxhY2f", "4m3SBn8Do3pK", "5uY8WYSzrh9U", "5rB79GWxs4wq", "4jJKhUg9MWgy", "aaKmsPig6TtB", "5Ftx9L4knKWi", "4h9S3nfByrjE", "wjRZdc64xNnU", "5b4hz8d7X84X", "2A2ANxVw68nZ", "2TAP5xYx7WYo", "3PaejpkRbzp6", "4EzBqgMBE1sw", "aQyVN2RowaC6", "32JDSXpaorxN", "suDF5ZBoR6oT", "54UWhxuEZiZW", "5rzwUgtZ58w8", "tso2BVCA2LBX", "5qi5YgFHVZrL", "5m2T8s8vAGZC", "3wzJZm5aQsWs"]; // the first characters of each signature
  const key = "atlas-scroll";
  const replace = history.replaceState.bind(history); // the browser's own, before the app wraps it

  // The saved file for an address of the app, or null.
  const fileOf = (u) => {
    const q = u.searchParams;
    const w = q.get("window") && q.get("window") !== "24h" ? `-${q.get("window")}` : "";
    if (u.pathname.startsWith("/arb/")) {
      const n = arbs.indexOf(u.pathname.split("/")[3]?.slice(0, 12));
      return n < 0 ? null : `token.html#a${n}`;
    }
    const name = u.pathname === "/" ? "index" : u.pathname.slice(1).replace("/", "-");
    if (name.startsWith("token-")) return mints.includes(name.slice(6)) ? `token.html#${mints.indexOf(name.slice(6))}${w}` : null;
    if (name === "tokens" && (q.get("q") || +(q.get("page") ?? 1) > 1)) return null;
    if (q.get("type") && q.get("sort") && q.get("sort") !== "leakage_rate") return null;
    const sort = q.get("sort") && q.get("sort") !== "leakage_rate" ? `-${q.get("sort")}` : "";
    const list = name === "tokens" ? (q.get("type") ? `-type-${q.get("type")}` : sort) : "";
    return /^(index|tokens|arbs|landing|searchers|validators|apps|markets|schedulers|methodology)$/.test(name) ? `${name}${w}${list}.html` : null;
  };
  // In a folder (a GitHub project page, a copy on disk) the app's addresses have no file behind them. Once the
  // app has set its address, show the saved file's instead, so a reload or a copied link opens the same page.
  const show = (u) =>
    new URL(dir).pathname !== "/" &&
    setTimeout(() => {
      const file = fileOf(u);
      if (file) replace(history.state, "", dir + file + (u.pathname === "/validators" ? u.search : "") + (file.includes("#") ? "" : u.hash));
    }, 300);
  // Served at a domain's root (GitHub Pages), an address can be the app's own: a reload, a shared link, or
  // 404.html passing on a path it has no file for (?go=). Load the saved file for it.
  const asked = new URLSearchParams(location.search).get("go");
  if (asked || !location.pathname.endsWith(".html")) {
    const app = new URL(asked ?? "/" + location.pathname.slice(new URL(dir).pathname.length) + location.search, "https://atlas.invalid");
    const want = fileOf(app) ?? "index.html";
    if (asked || want !== fileOf(page)) {
      location.replace(dir + want + (app.pathname === "/validators" ? app.search : "") + (asked ? "" : location.hash));
      return;
    }
  }

  let note;
  const say = () => {
    if (!note) {
      note = document.createElement("p");
      note.setAttribute("role", "status");
      note.style.cssText =
        "position:fixed;inset:auto 16px 16px auto;z-index:99;max-width:22rem;margin:0;padding:12px 16px;background:var(--ink);color:var(--ground,var(--bg,#111));border-radius:3px;font:500 .875rem/1.4 var(--sans)";
      document.body.append(note);
    }
    note.textContent = "This copy opens the tokens that have a saved page, and has no name search, no sorting within a type, and only the first page of each token list.";
    clearTimeout(note.t);
    note.t = setTimeout(() => ((note = void note.remove()), 0), 6000);
  };
  const go = (href) => {
    const u = new URL(href, page);
    const file = fileOf(u);
    if (!file) return say();
    // The validators page filters and sorts in the browser: the app only has to see the new address.
    const own = u.pathname === "/validators" && u.search;
    if (own && u.pathname === page.pathname && file === fileOf(page)) {
      history.replaceState(null, "", u.pathname + u.search);
      return show(u);
    }
    try {
      if (u.pathname === page.pathname) sessionStorage.setItem(key, String(scrollY));
      else sessionStorage.removeItem(key);
      if (own) sessionStorage.setItem(`${key}-to`, own);
    } catch {}
    const to = dir + file + u.hash;
    // From one token view to another only the part after # changes, which loads nothing by itself.
    if (document.baseURI && to.startsWith(`${dir}token.html`)) history.replaceState(null, "", `${dir}index.html`);
    location.assign(to);
  };

  window.TURBOPACK_CHUNK_BASE_PATH = "build/"; // as the script tags name their files, resolved by the base below
  const base = document.createElement("base");
  base.href = dir;
  document.head.prepend(base);
  const { hash } = location;
  try {
    // The validators page keeps its own choices (sort, filter, page) in the address: carry them over.
    const q = new URLSearchParams(page.search);
    if (page.pathname === "/validators") for (const [k, v] of new URLSearchParams(location.search)) if (k !== "window") q.set(k, v);
    history.replaceState(null, "", page.pathname + (q.size ? `?${q}` : "") + hash);
  } catch (e) {
    console.warn("atlas: address not set", e);
  }

  const fetched = window.fetch;
  const json = (f) => fetched(dir + f).then((r) => r.json());
  const save = async (name, w) => {
    const url = URL.createObjectURL(new Blob([await json(`csv-${w}.json`)], { type: "text/csv;charset=utf-8" }));
    Object.assign(document.createElement("a"), { href: url, download: name }).click();
    setTimeout(() => URL.revokeObjectURL(url), 10_000);
  };
  const replay = async () => {
    const [feed, ...logos] = await Promise.all([json("feed.json"), ...Array.from({ length: 2 }, (_, i) => json(`logos-${i}.json`))]);
    const all = logos.flat();
    for (const a of feed.data.arbs) if (a.token?.[2]) a.token[2] = all[a.token[2]];
    return Response.json(feed);
  };
  window.fetch = (input, init) => {
    const u = new URL(typeof input === "string" ? input : (input.url ?? input), page);
    if (u.pathname.endsWith("/api/arb-feed")) return replay();
    if (u.searchParams.has("_rsc")) return new Promise(() => {}); // the app's own prefetches: no server here
    return fetched(input, init);
  };
  addEventListener(
    "click",
    (e) => {
      const a = e.target.closest?.("a[href]");
      const href = a?.getAttribute("href");
      if (!href || a.target || !/^\/(?!\/)/.test(href)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (href.startsWith("/api/tokens-csv")) save(a.download, new URL(href, page).searchParams.get("window") ?? "24h");
      else go(href);
    },
    true,
  );
  // The search box holds a router of its own, which `go` below does not replace.
  addEventListener(
    "submit",
    (e) => {
      const mint = e.target.matches("form.search") && e.target.querySelector("input")?.value.trim();
      if (!mint || !/^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(mint)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      const w = new URLSearchParams(location.search).get("window");
      go(`/token/${mint}${w ? `?window=${w}` : ""}`);
    },
    true,
  );
  // Said up front on the token list, where the copy does less than the app. Added once React has
  // hydrated the list (a node it did not render breaks hydration), and again if a render drops it.
  const limits = () => {
    const bar = document.querySelector(".toolbar");
    const next = bar?.nextElementSibling;
    if (!next || next.hasAttribute("data-static-note") || !Object.keys(next).some((k) => k.startsWith("__reactFiber"))) return;
    const p = document.createElement("p");
    p.dataset.staticNote = "";
    p.style.cssText = "margin:8px 0 0;color:var(--ink-2);font-size:.8125rem;line-height:1.45";
    const a = Object.assign(document.createElement("a"), { className: "link", href: "https://github.com/yuca-gg/solana-analytics#run-it", textContent: "Run the app for all of it" });
    p.append("This hosted copy runs without a server, so it has no name search, no sorting within a type and only the first page of each list. ", a, ".");
    bar.after(p);
  };
  const wait = setInterval(() => {
    const r = window.next?.router;
    if (!r) return;
    clearInterval(wait);
    r.push = r.replace = go;
    r.prefetch = () => {};
    if (page.pathname === "/tokens") setInterval(limits, 500);
    try {
      const to = sessionStorage.getItem(`${key}-to`);
      sessionStorage.removeItem(`${key}-to`);
      if (to && page.pathname === "/validators") setTimeout(() => history.replaceState(null, "", page.pathname + to), 300);
    } catch {}
    setTimeout(() => show(new URL(location.href)), 300);
  }, 20);
  addEventListener("load", () => {
    try {
      const y = sessionStorage.getItem(key);
      if (y) scrollTo({ top: +y, behavior: "instant" });
      sessionStorage.removeItem(key);
    } catch {}
  });
})();
