export interface NotificationService {
  key: string;
  label: string;
  toolSlug: string;
  destinationLabel: string;
  placeholder: string;
  destinationKey: string;
  buildArguments: (destination: string, message: string) => Record<string, unknown>;
}

export const DEFAULT_MESSAGE = "{task} {status}: {summary}";

export const NOTIFICATION_SERVICES: Record<string, NotificationService> = {
  slack: {
    key: "slack",
    label: "Slack",
    toolSlug: "SLACK_SEND_MESSAGE",
    destinationLabel: "Channel",
    placeholder: "#general",
    destinationKey: "channel",
    buildArguments: (destination, message) => ({ channel: destination, text: message }),
  },
  discord: {
    key: "discord",
    label: "Discord",
    toolSlug: "DISCORD_SEND_MESSAGE",
    destinationLabel: "Channel ID",
    placeholder: "123456789012345678",
    destinationKey: "channel_id",
    buildArguments: (destination, message) => ({ channel_id: destination, content: message }),
  },
  telegram: {
    key: "telegram",
    label: "Telegram",
    toolSlug: "TELEGRAM_SEND_MESSAGE",
    destinationLabel: "Chat ID",
    placeholder: "123456789",
    destinationKey: "chat_id",
    buildArguments: (destination, message) => ({ chat_id: destination, text: message }),
  },
  gmail: {
    key: "gmail",
    label: "Gmail",
    toolSlug: "GMAIL_SEND_EMAIL",
    destinationLabel: "Email address",
    placeholder: "you@example.com",
    destinationKey: "recipient_email",
    buildArguments: (destination, message) => ({
      recipient_email: destination,
      user_id: "me",
      subject: "Keres task finished",
      body: message,
    }),
  },
  outlook: {
    key: "outlook",
    label: "Outlook",
    toolSlug: "OUTLOOK_SEND_EMAIL",
    destinationLabel: "Email address",
    placeholder: "you@example.com",
    destinationKey: "to",
    buildArguments: (destination, message) => ({
      to: destination,
      subject: "Keres task finished",
      body: message,
    }),
  },
};

export function newChannelId(): string {
  return `del_${Date.now().toString(36)}_${Math.floor(Math.random() * 1e6).toString(36)}`;
}
