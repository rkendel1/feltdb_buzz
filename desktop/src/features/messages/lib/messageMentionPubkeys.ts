import type { Channel } from "@/shared/api/types";
import { normalizePubkey } from "@/shared/lib/pubkey";

/**
 * Return the semantic recipients for an outgoing message.
 *
 * Stream messages notify only explicit mentions. A DM addresses every other
 * participant, so it must carry recipient `p` tags even when the composer text
 * contains no `@mention`. Agent harnesses and human notification subscriptions
 * both rely on those tags.
 *
 * A thread reply also addresses the author it replies to, per NIP-10. That is
 * not cosmetic: `require_mention` subscriptions add `#p` to the relay-side REQ
 * filter, so without this tag the relay never transmits the reply and an
 * @mentioned agent cannot see that it was answered.
 */
export function messageMentionPubkeys(
  channel: Channel,
  senderPubkey: string,
  explicitMentions: readonly string[] = [],
  parentAuthorPubkey?: string | null,
): string[] {
  const candidates =
    channel.channelType === "dm"
      ? [
          ...explicitMentions,
          ...channel.memberPubkeys,
          ...channel.participantPubkeys,
        ]
      : [
          ...explicitMentions,
          ...(parentAuthorPubkey ? [parentAuthorPubkey] : []),
        ];
  const sender = normalizePubkey(senderPubkey);

  return [...new Set(candidates.map(normalizePubkey))].filter(
    (pubkey) => pubkey.length > 0 && pubkey !== sender,
  );
}
