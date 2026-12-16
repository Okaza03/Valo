import { SectionHeading } from "@/components/section-heading"

export function Why() {
  return (
    <section id="why" className="relative py-20 sm:py-24">
      <div className="mx-auto max-w-6xl px-4 sm:px-6">
        <SectionHeading kicker="Why Valo?" title={<>Your files, <em className="text-primary">without the media server.</em></>} className="mb-8">
            <div className="flex flex-col gap-4 text-lg text-pretty text-muted-foreground">
              <p>
                Most ways to get a streaming-service feel for your own library start with a media server: a database to set up, accounts to
                manage, transcoding to tune, and another service to keep running. If your movies and shows already sit in folders on a
                NAS or a home server, that's a lot of machinery just to press play.
              </p>
              <p>
                Valo skips it. It's a native app, written in Rust with FFmpeg, that plays files straight from the web server you already
                have, and still gives you posters, Continue watching, seasons and episodes. When you want sign-in and progress that follows
                you between devices, the bundled one-file server adds them.
              </p>
            </div>
        </SectionHeading>
      </div>
    </section>
  )
}
