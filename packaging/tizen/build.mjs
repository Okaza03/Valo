// Builds the Samsung TV app's package, target/dist/valo-vX.Y.Z-samsungtv.wgt.
//
//   node packaging/tizen/build.mjs               signed, ready to install
//   node packaging/tizen/build.mjs --unsigned    without signatures (a check in CI)
//   node packaging/tizen/build.mjs --new-author author.pem
//       makes an author key and certificate to keep (see README.md)
//
// It needs Node, zip, unzip, curl and openssl, not Tizen Studio. A .wgt is a zip with two
// XML signatures in it: the author's, and a distributor's. TVs up to Tizen 6.5
// take the distributor certificate every Tizen SDK comes with. Newer ones want
// one made for that TV, so TizenBrew Installer signs the package again there.
import { execFileSync } from "node:child_process";
import { createHash, createSign, createVerify, X509Certificate } from "node:crypto";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "../..");
const ESBUILD = "esbuild@0.25.12";
// The SDK's certificates: public, the same for everyone.
const CERTS_URL = "https://download.tizen.org/sdk/tizenstudio/official/binary/certificate-generator_0.1.4_ubuntu-64.zip";
const CERTS_SHA256 = "446aa52f249205f4ad573173b02c9c38aa5de0316028b77dd189e44fd5f75964";
const CA_PASSWORD = "tizencertificatefordevelopercaroqkfwk";
const DISTRIBUTOR_PASSWORD = "tizenpkcs12passfordsigner";

// Out of the environment at once: npx and esbuild have no business with the key.
const AUTHOR = process.env.VALO_TIZEN_AUTHOR;
delete process.env.VALO_TIZEN_AUTHOR;

const run = (cmd, args, opts) => execFileSync(cmd, args, { stdio: ["ignore", "pipe", "inherit"], ...opts });

// ---------------------------------------------------------------- the files

function assemble(out, version) {
  const app = join(ROOT, "apps/tizen");
  const fill = name => readFileSync(join(HERE, name), "utf8").replaceAll("@VERSION@", version);
  writeFileSync(join(out, "config.xml"), fill("config.xml"));
  writeFileSync(join(out, "index.html"), fill("index.html"));
  cpSync(join(HERE, "icon.png"), join(out, "icon.png"));

  // the fonts live in the desktop app's folder; here they sit next to the CSS
  const css = readFileSync(join(app, "app.css"), "utf8").replace(/url\("([^"]+)"\)/g, (_, rel) => {
    cpSync(join(app, rel), join(out, basename(rel)));
    return `url("${basename(rel)}")`;
  });
  writeFileSync(join(out, "app.css"), css);

  run("npx", ["--yes", ESBUILD, join(app, "js/main.js"), "--bundle", "--format=iife", "--target=chrome63",
    "--charset=utf8", "--log-level=warning", `--outfile=${join(out, "valo.js")}`]);
}

// ------------------------------------------------------------ certificates

function sdkCertificates(tmp) {
  const file = join(tmp, "certs.zip");
  run("curl", ["-fsSL", "--retry", "3", "-o", file, CERTS_URL]);
  const zip = readFileSync(file);
  const sum = createHash("sha256").update(zip).digest("hex");
  if (sum !== CERTS_SHA256) throw new Error(`the SDK's certificates changed: sha256 ${sum}`);
  run("unzip", ["-q", file, "-d", join(tmp, "sdk")]);
  return join(tmp, "sdk/data/tools/certificate-generator/certificates");
}

const PEM_CERT = /-----BEGIN CERTIFICATE-----[^-]+-----END CERTIFICATE-----/g;
const PEM_KEY = /-----BEGIN (?:RSA )?PRIVATE KEY-----[^-]+-----END (?:RSA )?PRIVATE KEY-----/;

/** { key, chain }: a private key and its certificates, its own first. */
function identity(pem, what) {
  const key = (pem.match(PEM_KEY) || [])[0];
  let chain = (pem.match(PEM_CERT) || []).map(c => new X509Certificate(c));
  if (!key || !chain.length) throw new Error(`${what}: no private key or certificate`);
  const probe = createSign("RSA-SHA512").update("valo").sign(key);
  const own = chain.find(c => createVerify("RSA-SHA512").update("valo").verify(c.publicKey, probe));
  if (!own) throw new Error(`${what}: the certificate isn't the key's`);
  chain = [own, ...chain.filter(c => c !== own)];
  return { key, chain };
}

/** A new author, certified by the SDK's developer CA as Tizen Studio does it. */
function newAuthor(certs, tmp) {
  const f = n => join(tmp, n);
  writeFileSync(f("author.cnf"), "[v3]\nbasicConstraints=CA:TRUE\nkeyUsage=digitalSignature,nonRepudiation,keyEncipherment,dataEncipherment,keyCertSign\nextendedKeyUsage=codeSigning\n");
  run("openssl", ["req", "-new", "-newkey", "rsa:2048", "-nodes", "-keyout", f("author.key"), "-subj", "/CN=Valo", "-out", f("author.csr")], { stdio: "pipe" });
  run("openssl", ["x509", "-req", "-sha512", "-days", "9125", "-in", f("author.csr"),
    "-CA", join(certs, "developer/tizen-developer-ca.cer"), "-CAkey", join(certs, "developer/tizen-developer-ca-privatekey.pem"),
    "-passin", `pass:${CA_PASSWORD}`, "-set_serial", `0x${createHash("sha256").update(readFileSync(f("author.csr"))).digest("hex").slice(0, 15)}`,
    "-extfile", f("author.cnf"), "-extensions", "v3", "-out", f("author.cer")], { stdio: "pipe" });
  return [f("author.key"), f("author.cer"), join(certs, "developer/tizen-developer-ca.cer")]
    .map(p => readFileSync(p, "utf8").trim()).join("\n") + "\n";
}

function distributor(certs) {
  const p12 = join(certs, "distributor/sdk-public/tizen-distributor-signer.p12");
  // the file is from 2012: its encryption is in openssl's legacy set
  return run("openssl", ["pkcs12", "-legacy", "-in", p12, "-nodes", "-passin", `pass:${DISTRIBUTOR_PASSWORD}`]).toString();
}

// -------------------------------------------------------------- signatures

const NS = "http://www.w3.org/2000/09/xmldsig#";
const sha512 = data => createHash("sha512").update(data).digest("base64");
const wrap = b64 => b64.replace(/(.{76})(?=.)/g, "$1\n");

/**
 * The W3C's widget signature. Everything signed is written in canonical form
 * to begin with, so no XML library is needed to canonicalize it.
 */
export function signature(id, files, { key, chain }) {
  const role = id === "AuthorSignature" ? "author" : "distributor";
  const property = (name, body) => `<SignatureProperty Id="${name}" Target="#${id}">${body}</SignatureProperty>`;
  const properties = '<SignatureProperties xmlns:dsp="http://www.w3.org/2009/xmldsig-properties">' +
    property("profile", '<dsp:Profile URI="http://www.w3.org/ns/widgets-digsig#profile"></dsp:Profile>') +
    property("role", `<dsp:Role URI="http://www.w3.org/ns/widgets-digsig#role-${role}"></dsp:Role>`) +
    property("identifier", "<dsp:Identifier></dsp:Identifier>") + "</SignatureProperties></Object>";
  const reference = (uri, digest, transforms = "") => `<Reference URI="${uri}">\n${transforms}` +
    '<DigestMethod Algorithm="http://www.w3.org/2001/04/xmlenc#sha512"></DigestMethod>\n' +
    `<DigestValue>${wrap(digest)}</DigestValue>\n</Reference>\n`;
  const info = "\n" +
    '<CanonicalizationMethod Algorithm="http://www.w3.org/2001/10/xml-exc-c14n#"></CanonicalizationMethod>\n' +
    '<SignatureMethod Algorithm="http://www.w3.org/2001/04/xmldsig-more#rsa-sha512"></SignatureMethod>\n' +
    files.map(f => reference(encodeURIComponent(f.name), sha512(f.data))).join("") +
    reference("#prop", sha512(`<Object xmlns="${NS}" Id="prop">${properties}`),
      '<Transforms>\n<Transform Algorithm="http://www.w3.org/2006/12/xml-c14n11"></Transform>\n</Transforms>\n') +
    "</SignedInfo>";
  const value = createSign("RSA-SHA512").update(`<SignedInfo xmlns="${NS}">${info}`).sign(key, "base64");
  return `<Signature xmlns="${NS}" Id="${id}">\n<SignedInfo>${info}\n` +
    `<SignatureValue>\n${wrap(value)}\n</SignatureValue>\n<KeyInfo>\n<X509Data>\n` +
    chain.map(c => `<X509Certificate>\n${wrap(c.raw.toString("base64"))}\n</X509Certificate>\n`).join("") +
    `</X509Data>\n</KeyInfo>\n<Object Id="prop">${properties}\n</Signature>\n`;
}

function sign(out, author, dist) {
  const files = readdirSync(out).sort().map(name => ({ name, data: readFileSync(join(out, name)) }));
  const a = { name: "author-signature.xml", data: signature("AuthorSignature", files, author) };
  writeFileSync(join(out, a.name), a.data);
  writeFileSync(join(out, "signature1.xml"), signature("DistributorSignature", [a, ...files], dist));
}

// -------------------------------------------------------------------- main

function main(args) {
  const tmp = mkdtempSync(join(tmpdir(), "valo-tizen-"));
  try {
    if (args[0] === "--new-author") {
      if (!args[1] || existsSync(args[1])) throw new Error("--new-author needs the name of a file that doesn't exist yet");
      writeFileSync(args[1], newAuthor(sdkCertificates(tmp), tmp), { mode: 0o600 });
      console.log(args[1]);
      return;
    }
    const { version } = JSON.parse(readFileSync(join(ROOT, "package.json"), "utf8"));
    const out = join(tmp, "wgt");
    mkdirSync(out);
    assemble(out, version);
    if (args[0] !== "--unsigned") {
      const certs = sdkCertificates(tmp);
      let author = AUTHOR;
      if (!author) {
        console.log("::warning::VALO_TIZEN_AUTHOR isn't set; the Samsung TV app is signed with a throwaway author key");
        author = newAuthor(certs, tmp);
      }
      sign(out, identity(author, "the author"), identity(distributor(certs), "the distributor"));
    }
    const wgt = join(ROOT, `target/dist/valo-v${version}-samsungtv.wgt`);
    mkdirSync(dirname(wgt), { recursive: true });
    rmSync(wgt, { force: true });
    run("zip", ["-q", "-X", "-r", wgt, "."], { cwd: out });
    console.log(wgt);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
