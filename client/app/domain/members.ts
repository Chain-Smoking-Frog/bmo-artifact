import { inject } from "vue";

import { failureText } from "bmo-ui/app/domain/errors";

import { artifactAddress, everyPage } from "./artifact";
import { refusalCode } from "./shared-document";

import type { Translate } from "bmo-ui/shared/wording";
import type { ShareMember, ShareMemberRoad, SharePermission, SharePerson } from "bmo-ui/app/domain/share-members";
import type { ArtifactMemberSharePage } from "../../shared/types";

// The members a document is shared with (`docs/artifact.md`, "Member shares"): found through the console's
// people directory (bmo-ui's `docs/console-bundles.md`, "How a bundle mounts"), kept by the artifact service
// under each member's account key alone, and handed to bmo-ui's share dialog as the road its member part goes by.

/** What the console provides under `bmo-console-people`: the members of the reader's company. */
export interface PeopleDirectory {
  search: (words: string) => Promise<SharePerson[]>;
  person: (user: string) => Promise<SharePerson | null>;
  me: () => Promise<SharePerson | null>;
}

const PEOPLE_KEY = "bmo-console-people";

/** The console's people directory, or null where the console provides none and a document is shared by link alone. */
export function usePeopleDirectory(): PeopleDirectory | null {
  return inject<PeopleDirectory | null>(PEOPLE_KEY, null);
}

// A member the directory does not answer stands as the account key it is kept by.
async function personOf(people: PeopleDirectory, user: string): Promise<SharePerson> {
  const person = await people.person(user).catch(() => null);

  return person ?? { user, name: user, organization: "", jobTitle: "" };
}

function memberAddress(documentId: number, user?: string): string {
  const members = `/documents/${documentId}/members`;

  return artifactAddress(user === undefined ? members : `${members}/${encodeURIComponent(user)}`);
}

/** The road one document's members are found, read, shared with, changed and taken off by, granting `read` alone. */
export function memberRoad(documentId: number, people: PeopleDirectory): ShareMemberRoad {
  return {
    permissions: ["read"],
    search: (words) => people.search(words),
    read: async () => {
      const members = await everyPage<ArtifactMemberSharePage["items"][number]>(`/documents/${documentId}/members`);

      return Promise.all(members.map(async (member): Promise<ShareMember> => ({ person: await personOf(people, member.user), permission: member.permission })));
    },
    share: async (users: string[], permission: SharePermission) => {
      await $fetch(memberAddress(documentId), { method: "POST", body: { users, permission } });
    },
    change: async (user, permission) => {
      await $fetch(memberAddress(documentId, user), { method: "PATCH", body: { permission } });
    },
    remove: async (user) => {
      await $fetch(memberAddress(documentId, user), { method: "DELETE" });
    }
  };
}

// The service's code for a member share asked with a permission other than `read` (`docs/api.md`, "Member shares").
const READ_ONLY = "read-only";

/** The share dialog's reading of a failure: a permission refused because a document is shared to read alone, in the
 * reader's own words, and any other failure as bmo-ui reads it. */
export function shareFailure(t: Translate): (error: unknown, fallback: string) => string {
  return (error, fallback) =>
    refusalCode(error) === READ_ONLY ? t("artifact.error.member_read_only") : failureText(error, fallback);
}
